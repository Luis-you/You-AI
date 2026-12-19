mod key;
pub mod memory;
mod migrations;
mod provider_calls;
mod conversation;
mod cron;
mod codex;

pub(crate) use codex::{CodexSessionRow, NewCodexSession};
pub(crate) use cron::{CronJobRow, NewCronJob, NewCronJobInput};

pub(crate) use provider_calls::{NewProviderCall, ProviderCallCompletion, UsageStatsView};

use rusqlite::Connection;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, OnceLock},
};

const DATABASE_FILE: &str = "you-ai.db";
const WRAPPED_KEY_FILE: &str = "you-ai.key.dpapi";

/// 正式存储：SQLCipher 数据库 + DPAPI 包装的随机密钥。
/// 数据只写入运行时数据目录（Windows LocalAppData），不进入源码目录。
pub struct Storage {
    connection: Mutex<Connection>,
}

impl Storage {
    /// 在指定数据目录打开（不存在则创建）加密数据库并应用迁移。
    pub fn open_in_dir(data_dir: &Path) -> Result<Self, String> {
        register_vec_extension()?;
        fs::create_dir_all(data_dir)
            .map_err(|error| format!("无法创建数据目录 {}：{error}", data_dir.display()))?;

        let database_path = data_dir.join(DATABASE_FILE);
        let key_hex = key::load_or_create_key(&data_dir.join(WRAPPED_KEY_FILE))?;

        let mut connection =
            Connection::open(&database_path).map_err(|error| format!("无法打开数据库：{error}"))?;
        configure_cipher(&connection, &key_hex)?;

        // 错误 key 打开旧库时首个查询即失败，避免带着错误状态继续运行。
        connection
            .query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))
            .map_err(|error| format!("数据库密钥校验失败，文件可能已损坏或密钥不匹配：{error}"))?;

        let journal_mode: String = connection
            .query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))
            .map_err(|error| format!("无法启用 WAL：{error}"))?;
        if !journal_mode.eq_ignore_ascii_case("wal") {
            return Err(format!(
                "WAL 启用失败，当前 journal_mode 为 {journal_mode}。"
            ));
        }

        migrations::apply(&mut connection)?;
        memory::ensure_search_index(&mut connection)?;

        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    fn connection(&self) -> MutexGuard<'_, Connection> {
        self.connection.lock().expect("storage connection lock")
    }
}

fn register_vec_extension() -> Result<(), String> {
    static REGISTRATION: OnceLock<Result<(), String>> = OnceLock::new();
    REGISTRATION
        .get_or_init(|| unsafe {
            let result = rusqlite::ffi::sqlite3_auto_extension(Some(std::mem::transmute(
                sqlite_vec::sqlite3_vec_init as *const (),
            )));
            if result == rusqlite::ffi::SQLITE_OK {
                Ok(())
            } else {
                Err(format!("无法注册 sqlite-vec 扩展，错误码：{result}"))
            }
        })
        .clone()
}

fn new_record_id() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| format!("无法生成记录 ID：{error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn configure_cipher(connection: &Connection, key_hex: &str) -> Result<(), String> {
    // raw key 形式绕过 SQLCipher 的 KDF，密钥本身已是 256 位随机值。
    connection
        .pragma_update(None, "key", format!("x'{key_hex}'"))
        .map_err(|error| format!("无法设置数据库密钥：{error}"))?;
    connection
        .execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 3000;
             PRAGMA trusted_schema = OFF;
             PRAGMA secure_delete = ON;",
        )
        .map_err(|error| format!("无法应用数据库安全配置：{error}"))?;
    Ok(())
}

/// 运行时数据目录：LocalAppData\com.youai.desktop\data。
pub fn default_data_dir() -> Result<PathBuf, String> {
    let local_app_data = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| "无法读取 LOCALAPPDATA 环境变量。".to_string())?;
    Ok(PathBuf::from(local_app_data)
        .join("com.youai.desktop")
        .join("data"))
}

#[cfg(test)]
mod tests {
    use super::memory::NewMemory;
    use super::*;
    use crate::embeddings::{BGE_M3_MODEL_ID, EMBEDDING_DIMENSION};

    fn temp_data_dir(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "you-ai-storage-test-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system time")
                .as_nanos()
        ))
    }

    fn schema_version(storage: &Storage) -> i64 {
        storage
            .connection()
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |row| row.get(0),
            )
            .expect("read schema version")
    }

    #[test]
    fn database_file_is_encrypted_and_rejects_wrong_key() {
        let dir = temp_data_dir("encrypted");
        let secret = "这句话不能以明文出现在数据库文件里。";

        {
            let storage = Storage::open_in_dir(&dir).expect("open storage");
            storage
                .create_memory(NewMemory {
                    memory_type: "semantic",
                    content: secret,
                    subject: "测试用户",
                    source_event_id: None,
                    confidence: 0.9,
                    importance: 0.8,
                    sensitivity: "sensitive",
                    valid_from: None,
                    valid_to: None,
                })
                .expect("create memory");
            storage
                .connection()
                .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
                .expect("checkpoint");
        }

        let bytes = fs::read(dir.join(DATABASE_FILE)).expect("read database file");
        assert!(!bytes
            .windows(secret.len())
            .any(|window| window == secret.as_bytes()));

        let wrong_key = Connection::open(dir.join(DATABASE_FILE)).expect("open with wrong key");
        wrong_key
            .pragma_update(None, "key", "wrong-key")
            .expect("set wrong key");
        assert!(wrong_key
            .query_row::<i64, _, _>("SELECT count(*) FROM sqlite_master", [], |row| row.get(0))
            .is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrations_are_idempotent() {
        let dir = temp_data_dir("idempotent");

        let first = Storage::open_in_dir(&dir).expect("first open");
        assert_eq!(schema_version(&first), migrations::latest_version());
        drop(first);

        let second = Storage::open_in_dir(&dir).expect("second open");
        assert_eq!(schema_version(&second), migrations::latest_version());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn provider_call_lifecycle_records_metrics_without_content() {
        let dir = temp_data_dir("provider-call");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let call_id = storage
            .begin_provider_call(NewProviderCall {
                provider: "mimo",
                capability: "chat.stream",
                model: "mimo-v2.5",
            })
            .expect("begin provider call");

        storage
            .finish_provider_call(
                &call_id,
                ProviderCallCompletion {
                    status: "completed",
                    latency_ms: 125,
                    prompt_tokens: Some(12),
                    completion_tokens: Some(8),
                    attempt_count: 2,
                    http_status: Some(200),
                    failure_category: None,
                },
            )
            .expect("finish provider call");

        let saved = storage
            .latest_provider_call()
            .expect("read provider call")
            .expect("provider call exists");
        assert_eq!(saved.status, "completed");
        assert_eq!(saved.latency_ms, Some(125));
        assert_eq!(saved.prompt_tokens, Some(12));
        assert_eq!(saved.completion_tokens, Some(8));
        assert_eq!(saved.attempt_count, 2);
        assert!(saved.failure_category.is_none());

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn conversation_crud_and_v13_schema() {
        let dir = temp_data_dir("conversation");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        assert_eq!(schema_version(&storage), 16, "v16 迁移应已应用");

        // 创建 + key 复用
        let id = storage
            .create_conversation(Some("pet"), Some("桌宠会话"))
            .expect("create conversation");
        assert!(!id.is_empty());
        let resumed = storage
            .resume_conversation("pet")
            .expect("resume conversation")
            .expect("conversation exists");
        assert_eq!(resumed.id, id);
        assert_eq!(resumed.title.as_deref(), Some("桌宠会话"));
        assert!(storage.resume_conversation("missing").expect("resume").is_none());

        // 追加消息：序号递增 + 预览更新
        let message_a = storage
            .append_message(&id, "user", "早上好", None)
            .expect("append user message");
        let message_b = storage
            .append_message(&id, "assistant", "老师早上好！", Some(r#"{"tool":"none"}"#))
            .expect("append assistant message");
        assert_ne!(message_a, message_b);

        let history = storage.conversation_history(&id, 50).expect("history");
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].role, "user");
        assert_eq!(history[0].content, "早上好");
        assert_eq!(history[1].role, "assistant");
        assert_eq!(history[1].tool_calls_json.as_deref(), Some(r#"{"tool":"none"}"#));

        let conversations = storage.list_conversations(10).expect("list");
        assert_eq!(conversations.len(), 1);
        assert_eq!(
            conversations[0].last_message_preview.as_deref(),
            Some("老师早上好！")
        );

        // 归档后从列表消失，历史保留
        storage.archive_conversation(&id).expect("archive");
        assert!(storage.list_conversations(10).expect("list").is_empty());
        assert_eq!(storage.conversation_history(&id, 50).expect("history").len(), 2);

        // 删除级联清消息
        storage.delete_conversation(&id).expect("delete");
        assert!(storage.conversation_history(&id, 50).expect("history").is_empty());

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn usage_stats_aggregate_metadata_without_content() {
        let dir = temp_data_dir("usage-stats");
        let storage = Storage::open_in_dir(&dir).expect("open storage");

        let empty = storage.usage_stats().expect("empty usage stats");
        assert_eq!(empty.total_calls, 0);
        assert!(empty.by_capability.is_empty());
        assert!(empty.by_day.is_empty());

        let begin = |capability: &str, model: &str| {
            storage
                .begin_provider_call(NewProviderCall {
                    provider: "openai_compatible",
                    capability,
                    model,
                })
                .expect("begin provider call")
        };
        let finish = |id: String, status: &str, latency: i64, category: Option<&str>| {
            storage
                .finish_provider_call(
                    &id,
                    ProviderCallCompletion {
                        status,
                        latency_ms: latency,
                        prompt_tokens: Some(100),
                        completion_tokens: Some(50),
                        attempt_count: 1,
                        http_status: Some(200),
                        failure_category: category,
                    },
                )
                .expect("finish provider call")
        };

        finish(
            begin("chat.stream", "deepseek-v4-flash"),
            "completed",
            1200,
            None,
        );
        finish(
            begin("chat.stream", "deepseek-v4-flash"),
            "failed",
            900,
            Some("rate_limited"),
        );
        finish(
            begin("vision.single_frame", "vision-model"),
            "cancelled",
            400,
            None,
        );
        // 未收尾的 started 记录不参与统计，避免崩溃残留污染计数。
        begin("tts.synthesize", "tts-model");

        let stats = storage.usage_stats().expect("usage stats");
        assert_eq!(stats.total_calls, 3);
        assert_eq!(stats.completed_calls, 1);
        assert_eq!(stats.failed_calls, 1);
        assert_eq!(stats.cancelled_calls, 1);
        assert_eq!(stats.prompt_tokens, 300);
        assert_eq!(stats.completion_tokens, 150);
        assert_eq!(stats.avg_latency_ms, Some(1200.0));

        let chat = stats
            .by_capability
            .iter()
            .find(|row| row.name == "chat.stream")
            .expect("chat capability row");
        assert_eq!(chat.calls, 2);
        assert_eq!(chat.failed_calls, 1);
        assert_eq!(chat.prompt_tokens, 200);

        let flash = stats
            .by_model
            .iter()
            .find(|row| row.name == "deepseek-v4-flash")
            .expect("model row");
        assert_eq!(flash.calls, 2);

        let limited = stats
            .failure_categories
            .iter()
            .find(|row| row.category == "rate_limited")
            .expect("failure category row");
        assert_eq!(limited.calls, 1);

        assert_eq!(stats.by_day.len(), 1);
        assert_eq!(stats.by_day[0].calls, 3);

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    fn sample_memory<'a>(content: &'a str) -> NewMemory<'a> {
        NewMemory {
            memory_type: "semantic",
            content,
            subject: "用户偏好",
            source_event_id: Some("message-001"),
            confidence: 0.92,
            importance: 0.75,
            sensitivity: "normal",
            valid_from: Some("2026-07-27T10:00:00Z"),
            valid_to: None,
        }
    }

    fn unit_embedding(axis: usize) -> Vec<f32> {
        let mut embedding = vec![0.0; EMBEDDING_DIMENSION];
        embedding[axis] = 1.0;
        embedding
    }

    #[test]
    fn memories_persist_across_reopen_with_initial_version() {
        let dir = temp_data_dir("memory-roundtrip");
        let memory_id;

        {
            let storage = Storage::open_in_dir(&dir).expect("open storage");
            let memory = storage
                .create_memory(sample_memory("用户偏好简洁直接的中文回复。"))
                .expect("create memory");
            memory_id = memory.id.clone();
            assert_eq!(memory.status, "active");
            assert_eq!(memory.memory_type, "semantic");
            assert_eq!(memory.source_event_id.as_deref(), Some("message-001"));
        }

        let reopened = Storage::open_in_dir(&dir).expect("reopen storage");
        let memory = reopened
            .get_memory(&memory_id)
            .expect("read memory")
            .expect("memory persisted");
        assert_eq!(memory.content, "用户偏好简洁直接的中文回复。");
        assert_eq!(memory.confidence, 0.92);
        assert_eq!(memory.importance, 0.75);
        assert_eq!(memory.sensitivity, "normal");
        assert!(memory.valid_to.is_none());
        assert!(memory.deleted_at.is_none());
        assert!(!memory.created_at.is_empty());
        assert!(!memory.updated_at.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn conflicting_same_subject_memory_auto_supersedes() {
        let dir = temp_data_dir("memory-subject-conflict");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let original = storage
            .create_memory(sample_memory("用户最喜欢的颜色是蓝色。"))
            .expect("create original");

        // 同主题、内容实质不同（事实变更/矛盾）的新事实经候选管线写入：
        // 自动挂替代链，旧版本 superseded，不再静默并存两条矛盾记忆（AG-008）。
        let audit = crate::storage::memory::MemoryCandidateAudit {
            hermes_session_id: None,
            conversation_id: None,
            source_user_message_id: None,
            source_assistant_message_id: None,
            decision: "accepted",
            reason_code: "extracted_from_turn",
            extractor: "openai_compatible",
        };
        let conflicting = NewMemory {
            content: "用户最喜欢的颜色是红色。",
            valid_from: None,
            ..sample_memory("unused")
        };
        let accepted = storage
            .create_memory_with_candidate_audit(conflicting, audit)
            .expect("conflicting candidate accepted with supersede");

        let old = storage
            .get_memory(&original.id)
            .expect("read old")
            .expect("old exists");
        assert_eq!(old.status, "superseded");
        assert_eq!(accepted.status, "active");
        assert_eq!(accepted.supersedes_id.as_deref(), Some(original.id.as_str()));
        let active = storage.list_active_memories(10).expect("list active");
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].id, accepted.id);

        // 完全重复（同 canonical key）仍走原拒绝路径，不被误判为冲突。
        let duplicate_audit = crate::storage::memory::MemoryCandidateAudit {
            hermes_session_id: None,
            conversation_id: None,
            source_user_message_id: None,
            source_assistant_message_id: None,
            decision: "accepted",
            reason_code: "extracted_from_turn",
            extractor: "openai_compatible",
        };
        let duplicate = NewMemory {
            content: "用户最喜欢的颜色是红色。",
            valid_from: None,
            ..sample_memory("unused")
        };
        assert!(storage
            .create_memory_with_candidate_audit(duplicate, duplicate_audit)
            .is_err());

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn content_similarity_buckets_chinese_variants() {
        use crate::storage::memory::content_similarity;
        assert!(content_similarity("用户最喜欢的颜色是蓝色。", "用户最喜欢的颜色是蓝色。") > 0.99);
        // 仅关键事实不同：相似度掉出替代阈值（<0.85）。
        assert!(content_similarity("用户最喜欢的颜色是蓝色。", "用户最喜欢的颜色是红色。") < 0.85);
        assert_eq!(content_similarity("", "非空"), 0.0);
        assert_eq!(content_similarity("", ""), 1.0);
    }

    #[test]
    fn correcting_memory_preserves_old_fact_and_marks_new_fact_active() {
        let dir = temp_data_dir("memory-correction");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let original = storage
            .create_memory(sample_memory("用户喜欢深色主题。"))
            .expect("create original memory");
        let corrected = storage
            .supersede_memory(
                &original.id,
                NewMemory {
                    content: "用户目前使用浅色主题。",
                    valid_from: None,
                    ..sample_memory("unused")
                },
                "用户主动纠正",
            )
            .expect("correct memory");

        let old = storage
            .get_memory(&original.id)
            .expect("read original")
            .expect("original exists");
        assert_eq!(old.content, "用户喜欢深色主题。");
        assert_eq!(old.status, "superseded");
        assert!(old.valid_to.is_some());
        assert_eq!(corrected.status, "active");
        assert_eq!(corrected.valid_from, original.valid_from);
        assert_eq!(
            corrected.supersedes_id.as_deref(),
            Some(original.id.as_str())
        );
        assert_eq!(corrected.content, "用户目前使用浅色主题。");

        let active = storage
            .list_active_memories(10)
            .expect("list active memories");
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].id, corrected.id);

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn hard_delete_rolls_back_when_deletion_audit_cannot_be_written() {
        let dir = temp_data_dir("memory-hard-delete-rollback");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let memory = storage
            .create_memory(sample_memory("用户喜欢在上午处理复杂任务。"))
            .expect("create memory");
        storage
            .replace_memory_embedding(&memory.id, BGE_M3_MODEL_ID, &unit_embedding(8))
            .expect("index memory");
        storage
            .connection()
            .execute_batch(
                "CREATE TRIGGER fail_memory_deletion_audit
                 BEFORE INSERT ON memory_deletion_audits
                 BEGIN
                    SELECT RAISE(ABORT, 'forced deletion audit failure');
                 END;",
            )
            .expect("install deletion audit failure trigger");

        assert!(storage.hard_delete_memory_chain(&memory.id).is_err());
        storage
            .connection()
            .execute_batch("DROP TRIGGER fail_memory_deletion_audit")
            .expect("remove deletion audit failure trigger");

        assert_eq!(
            storage
                .get_memory(&memory.id)
                .expect("read memory after rollback")
                .expect("memory remains")
                .content,
            "用户喜欢在上午处理复杂任务。"
        );
        assert_eq!(
            storage
                .connection()
                .query_row(
                    "SELECT COUNT(*) FROM memory_versions WHERE memory_id = ?1",
                    rusqlite::params![memory.id],
                    |row| row.get::<_, i64>(0),
                )
                .expect("count versions after rollback"),
            1
        );
        assert_eq!(
            storage
                .connection()
                .query_row("SELECT COUNT(*) FROM memory_fts", [], |row| row
                    .get::<_, i64>(0))
                .expect("count preserved keyword index"),
            1
        );
        assert_eq!(
            storage
                .connection()
                .query_row("SELECT COUNT(*) FROM memory_embeddings", [], |row| row
                    .get::<_, i64>(0))
                .expect("count preserved vector metadata"),
            1
        );

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn vector_index_tracks_pending_records_staleness_and_nearest_neighbors() {
        let dir = temp_data_dir("memory-vector-search");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let dark = storage
            .create_memory(NewMemory {
                content: "用户偏好深色主题。",
                subject: "界面主题",
                ..sample_memory("unused")
            })
            .expect("create dark preference");
        let light = storage
            .create_memory(NewMemory {
                content: "用户偏好浅色主题。",
                subject: "界面主题",
                ..sample_memory("unused")
            })
            .expect("create light preference");

        let pending = storage
            .list_pending_memory_embeddings(BGE_M3_MODEL_ID, 10)
            .expect("list pending embeddings");
        assert_eq!(pending.len(), 2);
        assert!(pending.iter().any(|memory| memory.memory_id == dark.id));
        assert!(pending.iter().any(|memory| memory.memory_id == light.id));

        let dark_embedding = unit_embedding(0);
        let light_embedding = unit_embedding(1);
        storage
            .replace_memory_embedding(&dark.id, BGE_M3_MODEL_ID, &dark_embedding)
            .expect("index dark preference");
        storage
            .replace_memory_embedding(&light.id, BGE_M3_MODEL_ID, &light_embedding)
            .expect("index light preference");
        assert!(storage
            .list_pending_memory_embeddings(BGE_M3_MODEL_ID, 10)
            .expect("list indexed memories")
            .is_empty());

        storage
            .connection()
            .execute(
                "UPDATE memory_items SET updated_at = '2030-01-01T00:00:00.000Z' WHERE id = ?1",
                rusqlite::params![dark.id],
            )
            .expect("make vector source stale");
        let stale = storage
            .list_pending_memory_embeddings(BGE_M3_MODEL_ID, 10)
            .expect("list stale embedding");
        assert_eq!(stale.len(), 1);
        assert_eq!(stale[0].memory_id, dark.id);

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn correction_deletion_and_rebuild_remove_or_requeue_vector_indexes() {
        let dir = temp_data_dir("memory-vector-lifecycle");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let original = storage
            .create_memory(sample_memory("用户偏好深色主题。"))
            .expect("create original memory");
        let original_embedding = unit_embedding(2);
        storage
            .replace_memory_embedding(&original.id, BGE_M3_MODEL_ID, &original_embedding)
            .expect("index original memory");

        let replacement = storage
            .supersede_memory(
                &original.id,
                NewMemory {
                    content: "用户现在偏好浅色主题。",
                    valid_from: None,
                    ..sample_memory("unused")
                },
                "用户纠正",
            )
            .expect("correct memory");
        assert_eq!(
            storage
                .list_pending_memory_embeddings(BGE_M3_MODEL_ID, 10)
                .expect("list replacement pending embeddings")[0]
                .memory_id,
            replacement.id
        );

        let replacement_embedding = unit_embedding(3);
        storage
            .replace_memory_embedding(&replacement.id, BGE_M3_MODEL_ID, &replacement_embedding)
            .expect("index replacement memory");
        storage
            .hard_delete_memory_chain(&replacement.id)
            .expect("delete replacement memory chain");

        let active = storage
            .create_memory(sample_memory("用户偏好自动保存设置。"))
            .expect("create active memory");
        let active_embedding = unit_embedding(4);
        storage
            .replace_memory_embedding(&active.id, BGE_M3_MODEL_ID, &active_embedding)
            .expect("index active memory");
        storage
            .rebuild_memory_vector_index()
            .expect("clear rebuildable vector index");
        assert_eq!(
            storage
                .connection()
                .query_row("SELECT COUNT(*) FROM memory_embeddings", [], |row| {
                    row.get::<_, i64>(0)
                })
                .expect("count rebuilt vector metadata"),
            0
        );
        let pending = storage
            .list_pending_memory_embeddings(BGE_M3_MODEL_ID, 10)
            .expect("list requeued embeddings");
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].memory_id, active.id);

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn vector_index_rejects_invalid_input_and_rolls_back_failed_metadata_write() {
        let dir = temp_data_dir("memory-vector-validation");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let memory = storage
            .create_memory(sample_memory("用户偏好快捷键操作。"))
            .expect("create memory");
        let embedding = unit_embedding(5);

        assert!(storage.list_pending_memory_embeddings("BGE-M3", 1).is_err());
        assert!(storage
            .list_pending_memory_embeddings(BGE_M3_MODEL_ID, 0)
            .is_err());
        assert!(storage
            .replace_memory_embedding(&memory.id, BGE_M3_MODEL_ID, &embedding[..1023])
            .is_err());
        storage
            .connection()
            .execute_batch(
                "DROP TABLE memory_embeddings;
                 CREATE TABLE memory_embeddings (
                     memory_id TEXT PRIMARY KEY,
                     model_id TEXT NOT NULL CHECK (length(model_id) = 0),
                     source_updated_at TEXT NOT NULL,
                     vector_rowid INTEGER NOT NULL UNIQUE,
                     indexed_at TEXT NOT NULL
                 );",
            )
            .expect("replace vector metadata table with failing schema");
        assert!(storage
            .replace_memory_embedding(&memory.id, BGE_M3_MODEL_ID, &embedding)
            .is_err());
        assert_eq!(
            storage
                .connection()
                .query_row("SELECT COUNT(*) FROM memory_vec", [], |row| row
                    .get::<_, i64>(0))
                .expect("count vector rows after rollback"),
            0
        );

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn memory_write_rolls_back_if_search_index_write_fails() {
        let dir = temp_data_dir("memory-search-rollback");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        storage
            .connection()
            .execute_batch(
                "DROP TABLE memory_fts;
                 CREATE TABLE memory_fts (
                     memory_id TEXT NOT NULL CHECK (length(memory_id) = 0),
                     subject TEXT NOT NULL,
                     content TEXT NOT NULL,
                     search_terms TEXT NOT NULL
                 );",
            )
            .expect("replace fts table with failing index table");

        assert!(storage
            .create_memory(sample_memory("这条记忆不应残留。"))
            .is_err());
        assert_eq!(
            storage
                .connection()
                .query_row("SELECT COUNT(*) FROM memory_items", [], |row| row
                    .get::<_, i64>(0))
                .expect("count memories"),
            0
        );
        assert_eq!(
            storage
                .connection()
                .query_row("SELECT COUNT(*) FROM memory_versions", [], |row| row
                    .get::<_, i64>(0))
                .expect("count versions"),
            0
        );
        assert_eq!(
            storage
                .connection()
                .query_row("SELECT COUNT(*) FROM memory_fts", [], |row| row
                    .get::<_, i64>(0))
                .expect("count search index rows"),
            0
        );

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn version_five_database_rebuilds_active_memory_search_index_on_open() {
        let dir = temp_data_dir("memory-search-v5-upgrade");
        let database_path = dir.join(DATABASE_FILE);
        let wrapped_key_path = dir.join(WRAPPED_KEY_FILE);

        drop(Storage::open_in_dir(&dir).expect("create latest database"));

        let key_hex = key::load_or_create_key(&wrapped_key_path).expect("load database key");
        let connection = Connection::open(&database_path).expect("open database");
        configure_cipher(&connection, &key_hex).expect("configure database cipher");
        connection
            .execute_batch(
                "DROP TABLE memory_vec;
                 DROP TABLE memory_embeddings;
                 DROP TABLE memory_fts;
                 DROP TABLE memory_deletion_audits;
                 DELETE FROM schema_migrations WHERE version IN (6, 7, 8);",
            )
            .expect("restore version five schema state");
        connection
            .execute(
                "INSERT INTO memory_items (
                    id, type, content, subject, confidence, importance, sensitivity
                 ) VALUES (
                    'legacy-memory', 'semantic', '用户长期偏好简洁的中文回复。',
                    '回复风格', 0.9, 0.8, 'normal'
                 )",
                [],
            )
            .expect("insert version five memory");
        drop(connection);

        let upgraded = Storage::open_in_dir(&dir).expect("upgrade storage");
        assert_eq!(
            upgraded
                .connection()
                .query_row("SELECT COUNT(*) FROM memory_fts", [], |row| {
                    row.get::<_, i64>(0)
                })
                .expect("count rebuilt index"),
            1
        );

        drop(upgraded);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn version_six_database_preserves_memories_and_starts_with_an_empty_vector_index() {
        let dir = temp_data_dir("memory-vector-v6-upgrade");
        let database_path = dir.join(DATABASE_FILE);
        let wrapped_key_path = dir.join(WRAPPED_KEY_FILE);

        drop(Storage::open_in_dir(&dir).expect("create latest database"));

        let key_hex = key::load_or_create_key(&wrapped_key_path).expect("load database key");
        let connection = Connection::open(&database_path).expect("open database");
        configure_cipher(&connection, &key_hex).expect("configure database cipher");
        connection
            .execute_batch(
                "DROP TABLE memory_vec;
                 DROP TABLE memory_embeddings;
                 DROP TABLE memory_deletion_audits;
                 DELETE FROM schema_migrations WHERE version IN (7, 8);
                 INSERT INTO memory_items (
                     id, type, content, subject, confidence, importance, sensitivity
                 ) VALUES (
                     'version-six-memory', 'semantic', '用户偏好简洁回复。',
                     '回复风格', 0.9, 0.8, 'normal'
                 );",
            )
            .expect("restore version six schema state");
        drop(connection);

        let upgraded = Storage::open_in_dir(&dir).expect("upgrade storage");
        assert_eq!(schema_version(&upgraded), migrations::latest_version());
        assert_eq!(
            upgraded
                .get_memory("version-six-memory")
                .expect("read upgraded memory")
                .expect("memory remains")
                .content,
            "用户偏好简洁回复。"
        );
        let pending = upgraded
            .list_pending_memory_embeddings(BGE_M3_MODEL_ID, 10)
            .expect("list post-upgrade pending embeddings");
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].memory_id, "version-six-memory");
        assert_eq!(
            upgraded
                .connection()
                .query_row("SELECT COUNT(*) FROM memory_vec", [], |row| row
                    .get::<_, i64>(0))
                .expect("count post-upgrade vectors"),
            0
        );

        drop(upgraded);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn memory_write_rolls_back_if_audit_version_cannot_be_saved() {
        let dir = temp_data_dir("memory-rollback");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        storage
            .connection()
            .execute_batch(
                "CREATE TRIGGER fail_memory_version_insert
                 BEFORE INSERT ON memory_versions
                 BEGIN
                     SELECT RAISE(ABORT, 'forced memory version failure');
                 END;",
            )
            .expect("install memory failure trigger");

        assert!(storage
            .create_memory(sample_memory("这条记忆不应残留。"))
            .is_err());
        storage
            .connection()
            .execute_batch("DROP TRIGGER fail_memory_version_insert")
            .expect("remove memory failure trigger");
        assert!(storage
            .list_active_memories(10)
            .expect("list active memories")
            .is_empty());
        assert_eq!(
            storage
                .connection()
                .query_row("SELECT COUNT(*) FROM memory_versions", [], |row| row
                    .get::<_, i64>(0))
                .expect("count memory versions"),
            0
        );

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_memory_input_is_rejected_before_write() {
        let dir = temp_data_dir("memory-validation");
        let storage = Storage::open_in_dir(&dir).expect("open storage");

        assert!(storage
            .create_memory(NewMemory {
                memory_type: "unknown",
                content: "有效内容",
                subject: "主题",
                source_event_id: None,
                confidence: 1.1,
                importance: 0.5,
                sensitivity: "normal",
                valid_from: None,
                valid_to: None,
            })
            .is_err());
        assert!(storage
            .create_memory(NewMemory {
                memory_type: "semantic",
                content: "   ",
                subject: "主题",
                source_event_id: None,
                confidence: 0.5,
                importance: 0.5,
                sensitivity: "normal",
                valid_from: None,
                valid_to: None,
            })
            .is_err());
        assert!(storage
            .list_active_memories(0)
            .expect_err("zero limit rejected")
            .contains("数量"));
        assert!(storage
            .list_active_memories(10)
            .expect("list active memories")
            .is_empty());

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }
}
