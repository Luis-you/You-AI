mod key;
mod migrations;
mod repository;

#[cfg(test)]
pub(crate) use repository::NewMessage;
pub(crate) use repository::{
    CompletedTurn, ConversationRecord, MessageRecord, NewProviderCall, ProviderCallCompletion,
};

use rusqlite::Connection;
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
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

fn configure_cipher(connection: &Connection, key_hex: &str) -> Result<(), String> {
    // raw key 形式绕过 SQLCipher 的 KDF，密钥本身已是 256 位随机值。
    connection
        .pragma_update(None, "key", format!("x'{key_hex}'"))
        .map_err(|error| format!("无法设置数据库密钥：{error}"))?;
    connection
        .execute_batch("PRAGMA foreign_keys = ON; PRAGMA trusted_schema = OFF;")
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
    use super::*;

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
}
