mod key;
// P3-001 先交付存储契约，P3-002 才会从会话管线调用这些 API。
#[allow(dead_code)]
pub(crate) mod memory;
mod migrations;
mod relationship;
mod repository;

#[cfg(test)]
pub(crate) use repository::NewMessage;
pub(crate) use repository::{
    AgentTurn, CompletedTurn, ConversationRecord, MessageRecord, NewProviderCall,
    ProviderCallCompletion,
};

use rusqlite::Connection;
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, OnceLock},
};

const DATABASE_FILE: &str = "you-ai.db";
const WRAPPED_KEY_FILE: &str = "you-ai.key.dpapi";

/// 正式存储：SQLCipher 数据库 + DPAPI 包装的随机密钥。
/// 数据只写入运行时数据目录（Windows LocalAppData），不进入源码目录。
pub(crate) struct Storage {
    connection: Mutex<Connection>,
    database_path: PathBuf,
    schema_version: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StorageStatus {
    pub(crate) database_path: String,
    pub(crate) schema_version: i64,
    pub(crate) cipher_version: String,
}

impl Storage {
    /// 在指定数据目录打开（不存在则创建）加密数据库并应用迁移。
    pub(crate) fn open_in_dir(data_dir: &Path) -> Result<Self, String> {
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

        let schema_version = migrations::apply(&mut connection)?;
        memory::ensure_search_index(&mut connection)?;

        Ok(Self {
            connection: Mutex::new(connection),
            database_path,
            schema_version,
        })
    }

    pub(crate) fn status(&self) -> Result<StorageStatus, String> {
        let cipher_version: String = self
            .connection()
            .query_row("PRAGMA cipher_version", [], |row| row.get(0))
            .map_err(|error| format!("无法读取 SQLCipher 版本：{error}"))?;
        Ok(StorageStatus {
            database_path: self.database_path.display().to_string(),
            schema_version: self.schema_version,
            cipher_version,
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
             PRAGMA trusted_schema = OFF;
             PRAGMA secure_delete = ON;",
        )
        .map_err(|error| format!("无法应用数据库安全配置：{error}"))?;
    Ok(())
}

/// 运行时数据目录：LocalAppData\com.youai.desktop\data。
pub(crate) fn default_data_dir() -> Result<PathBuf, String> {
    let local_app_data = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| "无法读取 LOCALAPPDATA 环境变量。".to_string())?;
    Ok(PathBuf::from(local_app_data)
        .join("com.youai.desktop")
        .join("data"))
}

#[cfg(test)]
mod tests {
    use super::memory::{MemoryCandidateAudit, NewMemory};
    use super::*;
    use crate::{
        embeddings::{BGE_M3_MODEL_ID, EMBEDDING_DIMENSION},
        emotion::EmotionAppraisal,
        relationship::RelationshipSource,
    };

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

    #[test]
    fn storage_opens_migrates_and_persists_conversations() {
        let dir = temp_data_dir("roundtrip");

        {
            let storage = Storage::open_in_dir(&dir).expect("open storage");
            let status = storage.status().expect("storage status");
            assert_eq!(status.schema_version, migrations::latest_version());
            assert!(!status.cipher_version.is_empty());

            let conversation = storage
                .create_conversation(Some("第一次对话"))
                .expect("create conversation");
            storage
                .append_message(NewMessage {
                    conversation_id: &conversation.id,
                    role: "user",
                    content: "你好，阿洛娜。",
                    status: "completed",
                    model: None,
                    prompt_tokens: None,
                    completion_tokens: None,
                })
                .expect("append user message");
            storage
                .append_message(NewMessage {
                    conversation_id: &conversation.id,
                    role: "assistant",
                    content: "老师你好！",
                    status: "completed",
                    model: Some("mimo-v2.5"),
                    prompt_tokens: Some(12),
                    completion_tokens: Some(6),
                })
                .expect("append assistant message");
        }

        // 重新打开：密钥从 DPAPI blob 解封，数据跨连接可读。
        let reopened = Storage::open_in_dir(&dir).expect("reopen storage");
        let conversation = reopened
            .latest_conversation()
            .expect("query latest conversation")
            .expect("conversation persisted");
        assert_eq!(conversation.title.as_deref(), Some("第一次对话"));

        let messages = reopened
            .list_messages(&conversation.id)
            .expect("list messages");
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, "user");
        assert_eq!(messages[1].model.as_deref(), Some("mimo-v2.5"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn conversation_list_and_direct_lookup_keep_independent_threads_available() {
        let dir = temp_data_dir("conversation-list");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let first = storage
            .create_conversation(Some("第一个话题"))
            .expect("create first conversation");
        let second = storage
            .create_conversation(Some("第二个话题"))
            .expect("create second conversation");

        let conversations = storage.list_conversations(50).expect("list conversations");
        assert_eq!(conversations.len(), 2);
        assert_eq!(conversations[0].id, second.id);
        assert_eq!(conversations[1].id, first.id);
        assert_eq!(
            storage
                .get_conversation(&first.id)
                .expect("lookup first conversation")
                .expect("first conversation exists")
                .title
                .as_deref(),
            Some("第一个话题")
        );
        assert!(storage
            .get_conversation("missing-conversation")
            .expect("lookup missing conversation")
            .is_none());

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn deleting_conversation_removes_messages_and_audits_but_keeps_long_term_memory() {
        let dir = temp_data_dir("conversation-delete");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let conversation = storage
            .create_conversation(Some("待删除对话"))
            .expect("create conversation");
        let user_message = storage
            .append_message(NewMessage {
                conversation_id: &conversation.id,
                role: "user",
                content: "用户消息",
                status: "completed",
                model: None,
                prompt_tokens: None,
                completion_tokens: None,
            })
            .expect("append user message");
        let assistant_message = storage
            .append_message(NewMessage {
                conversation_id: &conversation.id,
                role: "assistant",
                content: "助手消息",
                status: "completed",
                model: Some("test-model"),
                prompt_tokens: None,
                completion_tokens: None,
            })
            .expect("append assistant message");
        let memory = storage
            .create_memory_with_candidate_audit(
                NewMemory {
                    memory_type: "semantic",
                    content: "长期记忆独立保留",
                    subject: "测试用户",
                    source_event_id: Some(&user_message.id),
                    confidence: 0.95,
                    importance: 0.8,
                    sensitivity: "normal",
                    valid_from: None,
                    valid_to: None,
                },
                MemoryCandidateAudit {
                    conversation_id: &conversation.id,
                    source_user_message_id: &user_message.id,
                    source_assistant_message_id: &assistant_message.id,
                    decision: "accepted",
                    reason_code: "test",
                    extractor: "local_rule",
                },
            )
            .expect("create memory with audit");

        assert!(storage
            .delete_conversation(&conversation.id)
            .expect("delete conversation"));
        assert!(storage
            .get_conversation(&conversation.id)
            .expect("lookup deleted conversation")
            .is_none());
        assert!(storage
            .list_messages(&conversation.id)
            .expect("list deleted conversation messages")
            .is_empty());
        assert!(storage
            .latest_memory_candidate_audit()
            .expect("read remaining audit")
            .is_none());
        assert_eq!(
            storage
                .get_memory(&memory.id)
                .expect("lookup retained memory")
                .expect("memory remains")
                .content,
            "长期记忆独立保留"
        );
        assert!(!storage
            .delete_conversation(&conversation.id)
            .expect("delete missing conversation"));

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn database_file_is_encrypted_and_rejects_wrong_key() {
        let dir = temp_data_dir("encrypted");
        let secret = "这句话不能以明文出现在数据库文件里。";

        {
            let storage = Storage::open_in_dir(&dir).expect("open storage");
            let conversation = storage
                .create_conversation(None)
                .expect("create conversation");
            storage
                .append_message(NewMessage {
                    conversation_id: &conversation.id,
                    role: "user",
                    content: secret,
                    status: "completed",
                    model: None,
                    prompt_tokens: None,
                    completion_tokens: None,
                })
                .expect("append message");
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
        assert_eq!(first.schema_version, migrations::latest_version());
        drop(first);

        let second = Storage::open_in_dir(&dir).expect("second open");
        assert_eq!(second.schema_version, migrations::latest_version());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn relationship_state_persists_only_structured_appraisals_and_can_be_reset() {
        let dir = temp_data_dir("relationship-state");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let baseline = storage.relationship_state(1_000).expect("read baseline");

        let unchanged = storage
            .record_relationship_appraisal(EmotionAppraisal::None, 2_000)
            .expect("ignore none appraisal");
        assert_eq!(unchanged.last_source, RelationshipSource::Initial);

        let updated = storage
            .record_relationship_appraisal(EmotionAppraisal::Delight, 2_000)
            .expect("record structured appraisal");
        assert_eq!(updated.last_source, RelationshipSource::Delight);
        assert!(updated.trust > baseline.trust);

        drop(storage);
        let reopened = Storage::open_in_dir(&dir).expect("reopen storage");
        assert_eq!(
            reopened
                .relationship_state(2_000)
                .expect("read persisted state")
                .last_source,
            RelationshipSource::Delight
        );

        reopened
            .reset_relationship_state()
            .expect("reset relationship state");
        let reset = reopened
            .relationship_state(3_000)
            .expect("read reset state");
        assert_eq!(reset.last_source, RelationshipSource::Initial);
        assert_eq!(reset.trust, 0.5);

        drop(reopened);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn messages_keep_insertion_order_when_timestamps_match() {
        let dir = temp_data_dir("stable-order");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let conversation = storage
            .create_conversation(None)
            .expect("create conversation");
        let first = storage
            .append_message(NewMessage {
                conversation_id: &conversation.id,
                role: "user",
                content: "first",
                status: "completed",
                model: None,
                prompt_tokens: None,
                completion_tokens: None,
            })
            .expect("append first message");
        let second = storage
            .append_message(NewMessage {
                conversation_id: &conversation.id,
                role: "assistant",
                content: "second",
                status: "completed",
                model: None,
                prompt_tokens: None,
                completion_tokens: None,
            })
            .expect("append second message");

        storage
            .connection()
            .execute(
                "UPDATE messages
                 SET created_at = '2026-07-26T00:00:00.000Z',
                     id = CASE id
                         WHEN ?1 THEN 'ffffffffffffffffffffffffffffffff'
                         ELSE '00000000000000000000000000000000'
                     END
                 WHERE id IN (?1, ?2)",
                rusqlite::params![first.id, second.id],
            )
            .expect("force timestamp and id collision ordering");

        let messages = storage
            .list_messages(&conversation.id)
            .expect("list messages");
        assert_eq!(messages[0].content, "first");
        assert_eq!(messages[1].content, "second");

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn append_message_rolls_back_when_conversation_update_fails() {
        let dir = temp_data_dir("append-rollback");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let conversation = storage
            .create_conversation(None)
            .expect("create conversation");
        storage
            .connection()
            .execute_batch(
                "CREATE TRIGGER fail_conversation_update
                 BEFORE UPDATE ON conversations
                 BEGIN
                     SELECT RAISE(ABORT, 'forced update failure');
                 END;",
            )
            .expect("install failure trigger");

        let result = storage.append_message(NewMessage {
            conversation_id: &conversation.id,
            role: "user",
            content: "must roll back",
            status: "completed",
            model: None,
            prompt_tokens: None,
            completion_tokens: None,
        });
        assert!(result.is_err());

        storage
            .connection()
            .execute_batch("DROP TRIGGER fail_conversation_update")
            .expect("remove failure trigger");
        let messages = storage
            .list_messages(&conversation.id)
            .expect("list messages");
        assert!(messages.is_empty());

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn completed_turn_is_saved_as_a_pair_or_not_at_all() {
        let dir = temp_data_dir("completed-turn");
        let storage = Storage::open_in_dir(&dir).expect("open storage");

        let (conversation, user, assistant) = storage
            .append_completed_turn(CompletedTurn {
                conversation_id: None,
                new_conversation_title: "第一次聊天",
                user_content: "你好",
                assistant_content: "老师你好。",
                model: "mimo-v2.5",
                prompt_tokens: Some(8),
                completion_tokens: Some(6),
            })
            .expect("save completed turn");
        assert_eq!(conversation.title.as_deref(), Some("第一次聊天"));
        assert_eq!(user.role, "user");
        assert_eq!(assistant.role, "assistant");
        assert_eq!(assistant.model.as_deref(), Some("mimo-v2.5"));
        assert_eq!(
            storage
                .list_messages(&conversation.id)
                .expect("read saved messages")
                .len(),
            2
        );

        storage
            .connection()
            .execute_batch(
                "CREATE TRIGGER fail_conversation_update
                 BEFORE UPDATE ON conversations
                 BEGIN
                     SELECT RAISE(ABORT, 'forced update failure');
                 END;",
            )
            .expect("install failure trigger");
        let result = storage.append_completed_turn(CompletedTurn {
            conversation_id: None,
            new_conversation_title: "不应保存",
            user_content: "这轮会失败",
            assistant_content: "不会落盘",
            model: "mimo-v2.5",
            prompt_tokens: None,
            completion_tokens: None,
        });
        assert!(result.is_err());

        storage
            .connection()
            .execute_batch("DROP TRIGGER fail_conversation_update")
            .expect("remove failure trigger");
        let latest = storage
            .latest_conversation()
            .expect("read latest conversation")
            .expect("first conversation remains");
        assert_eq!(latest.id, conversation.id);
        assert_eq!(
            storage
                .list_messages(&conversation.id)
                .expect("read saved messages")
                .len(),
            2
        );

        drop(storage);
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
    fn accepted_candidate_memory_and_audit_commit_in_one_transaction() {
        let dir = temp_data_dir("candidate-accept");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let (conversation, user, assistant) = storage
            .append_completed_turn(CompletedTurn {
                conversation_id: None,
                new_conversation_title: "候选记忆测试",
                user_content: "我长期偏好简洁直接的中文回复。",
                assistant_content: "我记住这个偏好了。",
                model: "mimo-v2.5",
                prompt_tokens: None,
                completion_tokens: None,
            })
            .expect("save source turn");

        let memory = storage
            .create_memory_with_candidate_audit(
                NewMemory {
                    source_event_id: Some(&user.id),
                    ..sample_memory("用户长期偏好简洁直接的中文回复。")
                },
                MemoryCandidateAudit {
                    conversation_id: &conversation.id,
                    source_user_message_id: &user.id,
                    source_assistant_message_id: &assistant.id,
                    decision: "accepted",
                    reason_code: "accepted",
                    extractor: "mimo",
                },
            )
            .expect("write accepted candidate");

        assert_eq!(
            storage
                .list_memory_versions(&memory.id)
                .expect("list created version")
                .len(),
            1
        );
        let audit = storage
            .connection()
            .query_row(
                "SELECT decision, reason_code, memory_id
                 FROM memory_candidate_audits
                 WHERE source_user_message_id = ?1",
                rusqlite::params![user.id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                    ))
                },
            )
            .expect("read accepted audit");
        assert_eq!(audit.0, "accepted");
        assert_eq!(audit.1, "accepted");
        assert_eq!(audit.2.as_deref(), Some(memory.id.as_str()));

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn candidate_memory_write_rolls_back_if_candidate_audit_cannot_be_saved() {
        let dir = temp_data_dir("candidate-rollback");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let (conversation, user, assistant) = storage
            .append_completed_turn(CompletedTurn {
                conversation_id: None,
                new_conversation_title: "候选事务测试",
                user_content: "我长期偏好低打扰提醒。",
                assistant_content: "好的。",
                model: "mimo-v2.5",
                prompt_tokens: None,
                completion_tokens: None,
            })
            .expect("save source turn");
        storage
            .connection()
            .execute_batch(
                "CREATE TRIGGER fail_candidate_audit
                 BEFORE INSERT ON memory_candidate_audits
                 BEGIN
                     SELECT RAISE(ABORT, 'forced candidate audit failure');
                 END;",
            )
            .expect("install audit failure trigger");

        assert!(storage
            .create_memory_with_candidate_audit(
                NewMemory {
                    source_event_id: Some(&user.id),
                    ..sample_memory("用户长期偏好低打扰提醒。")
                },
                MemoryCandidateAudit {
                    conversation_id: &conversation.id,
                    source_user_message_id: &user.id,
                    source_assistant_message_id: &assistant.id,
                    decision: "accepted",
                    reason_code: "accepted",
                    extractor: "mimo",
                },
            )
            .is_err());
        storage
            .connection()
            .execute_batch("DROP TRIGGER fail_candidate_audit")
            .expect("remove audit failure trigger");

        assert!(storage
            .list_active_memories(10)
            .expect("list active memories")
            .is_empty());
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
                .query_row("SELECT COUNT(*) FROM memory_candidate_audits", [], |row| {
                    row.get::<_, i64>(0)
                })
                .expect("count candidate audits"),
            0
        );

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn duplicate_candidate_is_rejected_without_a_second_active_memory() {
        let dir = temp_data_dir("candidate-duplicate");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let (conversation, user, assistant) = storage
            .append_completed_turn(CompletedTurn {
                conversation_id: None,
                new_conversation_title: "候选去重测试",
                user_content: "我长期偏好简洁的中文回复。",
                assistant_content: "好的。",
                model: "mimo-v2.5",
                prompt_tokens: None,
                completion_tokens: None,
            })
            .expect("save source turn");
        let original = NewMemory {
            source_event_id: Some(&user.id),
            ..sample_memory("用户长期偏好 简洁的中文回复。")
        };
        storage
            .create_memory_with_candidate_audit(
                original.clone(),
                MemoryCandidateAudit {
                    conversation_id: &conversation.id,
                    source_user_message_id: &user.id,
                    source_assistant_message_id: &assistant.id,
                    decision: "accepted",
                    reason_code: "accepted",
                    extractor: "mimo",
                },
            )
            .expect("save original candidate");
        let duplicate = NewMemory {
            content: "用户长期偏好     简洁的中文回复。",
            ..original
        };

        assert!(storage
            .has_active_memory_duplicate(&duplicate)
            .expect("check duplicate"));
        storage
            .record_memory_candidate_audit(MemoryCandidateAudit {
                conversation_id: &conversation.id,
                source_user_message_id: &user.id,
                source_assistant_message_id: &assistant.id,
                decision: "rejected_duplicate",
                reason_code: "duplicate",
                extractor: "mimo",
            })
            .expect("record duplicate rejection");

        assert_eq!(
            storage
                .list_active_memories(10)
                .expect("list active memories")
                .len(),
            1
        );
        assert_eq!(
            storage
                .connection()
                .query_row(
                    "SELECT COUNT(*) FROM memory_candidate_audits
                     WHERE decision = 'rejected_duplicate'",
                    [],
                    |row| row.get::<_, i64>(0),
                )
                .expect("count duplicate audits"),
            1
        );

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sensitive_candidate_rejection_audit_has_no_candidate_body_column() {
        let dir = temp_data_dir("candidate-sensitive-audit");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let (conversation, user, assistant) = storage
            .append_completed_turn(CompletedTurn {
                conversation_id: None,
                new_conversation_title: "敏感候选测试",
                user_content: "这条消息包含敏感信息。",
                assistant_content: "好的。",
                model: "mimo-v2.5",
                prompt_tokens: None,
                completion_tokens: None,
            })
            .expect("save source turn");
        storage
            .record_memory_candidate_audit(MemoryCandidateAudit {
                conversation_id: &conversation.id,
                source_user_message_id: &user.id,
                source_assistant_message_id: &assistant.id,
                decision: "rejected_sensitive",
                reason_code: "sensitive_source",
                extractor: "local_rule",
            })
            .expect("record sensitive rejection");

        let audit_columns = storage
            .connection()
            .prepare("PRAGMA table_info(memory_candidate_audits)")
            .expect("prepare audit columns")
            .query_map([], |row| row.get::<_, String>(1))
            .expect("read audit columns")
            .collect::<Result<Vec<_>, _>>()
            .expect("collect audit columns");
        assert!(!audit_columns.contains(&"content".to_string()));
        assert!(!audit_columns.contains(&"evidence".to_string()));

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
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
            assert_eq!(
                storage
                    .list_memory_versions(&memory.id)
                    .expect("list initial version")
                    .len(),
                1
            );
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

        let old_versions = storage
            .list_memory_versions(&original.id)
            .expect("list original versions");
        assert_eq!(old_versions.len(), 2);
        assert_eq!(old_versions[0].operation, "created");
        assert_eq!(old_versions[1].operation, "superseded");
        assert_eq!(old_versions[1].memory_type, "semantic");
        assert_eq!(old_versions[1].subject, "用户偏好");
        assert_eq!(old_versions[1].content, "用户喜欢深色主题。");
        assert_eq!(
            old_versions[1].change_reason.as_deref(),
            Some("用户主动纠正")
        );

        let corrected_versions = storage
            .list_memory_versions(&corrected.id)
            .expect("list corrected versions");
        assert_eq!(corrected_versions.len(), 1);
        assert_eq!(corrected_versions[0].operation, "created");
        assert_eq!(
            corrected_versions[0].change_reason.as_deref(),
            Some("用户主动纠正")
        );

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn soft_deleted_memory_is_hidden_from_active_queries_with_audit_version() {
        let dir = temp_data_dir("memory-delete");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let memory = storage
            .create_memory(sample_memory("用户不希望在深夜收到提醒。"))
            .expect("create memory");

        storage
            .soft_delete_memory(&memory.id, "用户要求删除")
            .expect("soft delete memory");

        assert!(storage
            .list_active_memories(10)
            .expect("list active memories")
            .is_empty());
        let deleted = storage
            .get_memory(&memory.id)
            .expect("read deleted memory")
            .expect("deleted memory retained for audit");
        assert_eq!(deleted.status, "deleted");
        assert!(deleted.deleted_at.is_some());

        let versions = storage
            .list_memory_versions(&memory.id)
            .expect("list delete audit");
        assert_eq!(versions.len(), 2);
        assert_eq!(versions[1].version, 2);
        assert_eq!(versions[1].operation, "deleted");
        assert_eq!(versions[1].status, "deleted");
        assert_eq!(versions[1].change_reason.as_deref(), Some("用户要求删除"));

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn hard_delete_removes_the_entire_revision_chain_without_touching_chat_history() {
        let dir = temp_data_dir("memory-hard-delete");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let (conversation, user, assistant) = storage
            .append_completed_turn(CompletedTurn {
                conversation_id: None,
                new_conversation_title: "记忆删除测试",
                user_content: "我长期偏好在安静的环境工作。",
                assistant_content: "我会记住这个偏好。",
                model: "mimo-v2.5",
                prompt_tokens: None,
                completion_tokens: None,
            })
            .expect("save source turn");
        let original = storage
            .create_memory_with_candidate_audit(
                NewMemory {
                    source_event_id: Some(&user.id),
                    ..sample_memory("用户长期偏好在安静的环境工作。")
                },
                MemoryCandidateAudit {
                    conversation_id: &conversation.id,
                    source_user_message_id: &user.id,
                    source_assistant_message_id: &assistant.id,
                    decision: "accepted",
                    reason_code: "accepted",
                    extractor: "mimo",
                },
            )
            .expect("create original memory");
        let corrected = storage
            .supersede_memory(
                &original.id,
                NewMemory {
                    content: "用户目前偏好在有轻微白噪音的环境工作。",
                    source_event_id: Some(&user.id),
                    ..sample_memory("unused")
                },
                "用户主动纠正",
            )
            .expect("correct memory");
        storage
            .replace_memory_embedding(&corrected.id, BGE_M3_MODEL_ID, &unit_embedding(7))
            .expect("index corrected memory");

        let receipt = storage
            .hard_delete_memory_chain(&corrected.id)
            .expect("hard delete memory chain");

        assert_eq!(receipt.deleted_item_count, 2);
        assert_eq!(receipt.deleted_version_count, 3);
        assert_eq!(receipt.deleted_candidate_audit_count, 1);
        assert_eq!(receipt.deleted_search_index_count, 1);
        assert_eq!(receipt.deleted_vector_count, 1);
        assert!(storage
            .get_memory(&original.id)
            .expect("read original")
            .is_none());
        assert!(storage
            .get_memory(&corrected.id)
            .expect("read corrected")
            .is_none());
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
        assert_eq!(
            storage
                .connection()
                .query_row("SELECT COUNT(*) FROM memory_fts", [], |row| row
                    .get::<_, i64>(0))
                .expect("count keyword index rows"),
            0
        );
        assert_eq!(
            storage
                .connection()
                .query_row("SELECT COUNT(*) FROM memory_embeddings", [], |row| row
                    .get::<_, i64>(0))
                .expect("count vector metadata rows"),
            0
        );
        assert_eq!(
            storage
                .connection()
                .query_row("SELECT COUNT(*) FROM memory_vec", [], |row| row
                    .get::<_, i64>(0))
                .expect("count vector rows"),
            0
        );
        assert_eq!(
            storage
                .connection()
                .query_row("SELECT COUNT(*) FROM memory_candidate_audits", [], |row| {
                    row.get::<_, i64>(0)
                })
                .expect("count candidate audits"),
            0
        );
        assert_eq!(
            storage
                .connection()
                .query_row(
                    "SELECT deleted_item_count, deleted_version_count
                     FROM memory_deletion_audits",
                    [],
                    |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
                )
                .expect("read deletion audit"),
            (2, 3)
        );
        assert_eq!(
            storage
                .list_messages(&conversation.id)
                .expect("read preserved chat history")
                .len(),
            2
        );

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
                .list_memory_versions(&memory.id)
                .expect("read versions after rollback")
                .len(),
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
    fn chinese_and_ascii_memory_keyword_search_are_available() {
        let dir = temp_data_dir("memory-search");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let memory = storage
            .create_memory(NewMemory {
                content: "用户长期偏好简洁直接的中文回复，并在使用 MiMo v2。",
                ..sample_memory("unused")
            })
            .expect("create searchable memory");

        for query in ["中文回复", "简洁", "MiMo v2"] {
            let results = storage
                .search_active_memories(query, 10)
                .expect("search memory");
            assert_eq!(results.len(), 1, "query: {query}");
            assert_eq!(results[0].id, memory.id, "query: {query}");
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn memory_keyword_search_rejects_short_or_fts_syntax_queries() {
        let dir = temp_data_dir("memory-search-validation");
        let storage = Storage::open_in_dir(&dir).expect("open storage");

        for query in ["中", "中文*", "\"中文\"", "中文 OR 回复"] {
            assert!(
                storage.search_active_memories(query, 10).is_err(),
                "query should be rejected: {query}"
            );
        }
        assert!(storage.search_active_memories("中文", 0).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrected_or_deleted_memory_is_removed_from_keyword_search() {
        let dir = temp_data_dir("memory-search-lifecycle");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let original = storage
            .create_memory(sample_memory("用户偏好深色主题。"))
            .expect("create original memory");
        let corrected = storage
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

        assert!(storage
            .search_active_memories("深色", 10)
            .expect("search old memory")
            .is_empty());
        let corrected_results = storage
            .search_active_memories("浅色", 10)
            .expect("search corrected memory");
        assert_eq!(corrected_results.len(), 1);
        assert_eq!(corrected_results[0].id, corrected.id);

        storage
            .soft_delete_memory(&corrected.id, "用户要求删除")
            .expect("delete corrected memory");
        assert!(storage
            .search_active_memories("浅色", 10)
            .expect("search deleted memory")
            .is_empty());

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

        let nearest = storage
            .search_active_memories_by_vector(BGE_M3_MODEL_ID, &dark_embedding, 1)
            .expect("search nearest vector");
        assert_eq!(nearest.len(), 1);
        assert_eq!(nearest[0].id, dark.id);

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
        assert!(storage
            .search_active_memories_by_vector(BGE_M3_MODEL_ID, &original_embedding, 10)
            .expect("search corrected vector")
            .is_empty());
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
            .soft_delete_memory(&replacement.id, "用户要求删除")
            .expect("delete replacement memory");
        assert!(storage
            .search_active_memories_by_vector(BGE_M3_MODEL_ID, &replacement_embedding, 10)
            .expect("search deleted vector")
            .is_empty());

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
        assert!(storage
            .search_active_memories_by_vector(BGE_M3_MODEL_ID, &active_embedding, 10)
            .expect("search rebuilt vector index")
            .is_empty());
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
        let mut nan_embedding = embedding.clone();
        nan_embedding[0] = f32::NAN;
        assert!(storage
            .search_active_memories_by_vector(BGE_M3_MODEL_ID, &nan_embedding, 1)
            .is_err());
        assert!(storage
            .search_active_memories_by_vector(BGE_M3_MODEL_ID, &embedding, 0)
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
        let results = upgraded
            .search_active_memories("中文回复", 10)
            .expect("search rebuilt index");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, "legacy-memory");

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
        assert_eq!(
            upgraded
                .status()
                .expect("read storage status")
                .schema_version,
            migrations::latest_version()
        );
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
    fn memory_keyword_search_returns_only_active_memories_and_honors_limit() {
        let dir = temp_data_dir("memory-search-active-limit");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let lower_importance = storage
            .create_memory(NewMemory {
                content: "用户偏好中文回复。",
                subject: "回复偏好甲",
                importance: 0.4,
                ..sample_memory("unused")
            })
            .expect("create lower importance memory");
        let higher_importance = storage
            .create_memory(NewMemory {
                content: "用户偏好中文回复。",
                subject: "回复偏好乙",
                importance: 0.9,
                ..sample_memory("unused")
            })
            .expect("create higher importance memory");
        let deleted = storage
            .create_memory(NewMemory {
                content: "用户偏好中文回复。",
                subject: "回复偏好丙",
                ..sample_memory("unused")
            })
            .expect("create deleted memory");
        storage
            .soft_delete_memory(&deleted.id, "用户要求删除")
            .expect("delete memory");

        let limited = storage
            .search_active_memories("中文回复", 1)
            .expect("search with limit");
        assert_eq!(limited.len(), 1);
        assert_eq!(limited[0].id, higher_importance.id);

        let all_active = storage
            .search_active_memories("中文回复", 10)
            .expect("search active memories");
        assert_eq!(all_active.len(), 2);
        assert!(all_active
            .iter()
            .any(|memory| memory.id == lower_importance.id));
        assert!(all_active
            .iter()
            .any(|memory| memory.id == higher_importance.id));
        assert!(!all_active.iter().any(|memory| memory.id == deleted.id));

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
    fn memory_correction_and_delete_roll_back_if_final_audit_fails() {
        let dir = temp_data_dir("memory-mutation-rollback");
        let storage = Storage::open_in_dir(&dir).expect("open storage");
        let original = storage
            .create_memory(sample_memory("用户喜欢安静的工作环境。"))
            .expect("create original memory");

        storage
            .connection()
            .execute_batch(
                "CREATE TRIGGER fail_replacement_version
                 BEFORE INSERT ON memory_versions
                 WHEN NEW.operation = 'created'
                 BEGIN
                     SELECT RAISE(ABORT, 'forced replacement audit failure');
                 END;",
            )
            .expect("install replacement failure trigger");
        assert!(storage
            .supersede_memory(
                &original.id,
                NewMemory {
                    content: "用户现在可以接受轻音乐。",
                    valid_from: None,
                    ..sample_memory("unused")
                },
                "用户纠正",
            )
            .is_err());
        storage
            .connection()
            .execute_batch("DROP TRIGGER fail_replacement_version")
            .expect("remove replacement failure trigger");

        let after_failed_correction = storage
            .get_memory(&original.id)
            .expect("read original after correction failure")
            .expect("original remains");
        assert_eq!(after_failed_correction.status, "active");
        assert!(after_failed_correction.valid_to.is_none());
        assert_eq!(
            storage
                .list_memory_versions(&original.id)
                .expect("list versions after correction failure")
                .len(),
            1
        );
        let active = storage
            .list_active_memories(10)
            .expect("list active after correction failure");
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].id, original.id);

        storage
            .connection()
            .execute_batch(
                "CREATE TRIGGER fail_delete_version
                 BEFORE INSERT ON memory_versions
                 WHEN NEW.operation = 'deleted'
                 BEGIN
                     SELECT RAISE(ABORT, 'forced delete audit failure');
                 END;",
            )
            .expect("install delete failure trigger");
        assert!(storage
            .soft_delete_memory(&original.id, "用户要求删除")
            .is_err());
        storage
            .connection()
            .execute_batch("DROP TRIGGER fail_delete_version")
            .expect("remove delete failure trigger");

        let after_failed_delete = storage
            .get_memory(&original.id)
            .expect("read original after delete failure")
            .expect("original remains after delete failure");
        assert_eq!(after_failed_delete.status, "active");
        assert!(after_failed_delete.deleted_at.is_none());
        assert_eq!(
            storage
                .list_memory_versions(&original.id)
                .expect("list versions after delete failure")
                .len(),
            1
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
