use rusqlite::{params, Connection};

/// 阶段 1 骨架 schema：只建会话记录所需的表。
/// 长期记忆相关表（memory_items 等）属于阶段 3，禁止在此提前创建。
const MIGRATIONS: &[(i64, &str)] = &[
    (
        1,
        "
    CREATE TABLE conversations (
        id TEXT PRIMARY KEY,
        title TEXT,
        created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
        updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
        archived_at TEXT
    );

    CREATE TABLE messages (
        id TEXT PRIMARY KEY,
        conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
        role TEXT NOT NULL CHECK (role IN ('user', 'assistant', 'system')),
        content TEXT NOT NULL,
        status TEXT NOT NULL DEFAULT 'completed'
            CHECK (status IN ('completed', 'cancelled', 'failed')),
        created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
        model TEXT,
        prompt_tokens INTEGER,
        completion_tokens INTEGER
    );

    CREATE INDEX idx_messages_conversation
        ON messages(conversation_id, created_at);
    ",
    ),
    (
        2,
        "
        ALTER TABLE messages ADD COLUMN sequence INTEGER NOT NULL DEFAULT 0;

        UPDATE messages AS current
        SET sequence = (
            SELECT COUNT(*) - 1
            FROM messages AS earlier
            WHERE earlier.conversation_id = current.conversation_id
              AND (
                  earlier.created_at < current.created_at
                  OR (earlier.created_at = current.created_at AND earlier.rowid <= current.rowid)
              )
        );

        CREATE UNIQUE INDEX idx_messages_conversation_sequence
            ON messages(conversation_id, sequence);
        ",
    ),
    (
        3,
        "
        CREATE TABLE provider_calls (
            id TEXT PRIMARY KEY,
            provider TEXT NOT NULL,
            capability TEXT NOT NULL,
            model TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'started'
                CHECK (status IN ('started', 'completed', 'cancelled', 'failed')),
            started_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            completed_at TEXT,
            latency_ms INTEGER CHECK (latency_ms IS NULL OR latency_ms >= 0),
            prompt_tokens INTEGER CHECK (prompt_tokens IS NULL OR prompt_tokens >= 0),
            completion_tokens INTEGER CHECK (completion_tokens IS NULL OR completion_tokens >= 0),
            attempt_count INTEGER NOT NULL DEFAULT 1 CHECK (attempt_count > 0),
            http_status INTEGER,
            failure_category TEXT
        );

        CREATE INDEX idx_provider_calls_started_at ON provider_calls(started_at);
        ",
    ),
];

// 仅测试用于断言迁移全部应用。
#[cfg(test)]
pub(crate) fn latest_version() -> i64 {
    MIGRATIONS.last().map(|(version, _)| *version).unwrap_or(0)
}

pub(crate) fn apply(connection: &mut Connection) -> Result<i64, String> {
    connection
        .execute_batch(
            "
            CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY,
                applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            );
            ",
        )
        .map_err(|error| format!("无法初始化迁移记录表：{error}"))?;

    for (version, sql) in MIGRATIONS {
        let already_applied: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = ?1)",
                params![version],
                |row| row.get(0),
            )
            .map_err(|error| format!("无法读取迁移状态：{error}"))?;
        if already_applied {
            continue;
        }

        let transaction = connection
            .transaction()
            .map_err(|error| format!("无法开启迁移事务：{error}"))?;
        transaction
            .execute_batch(sql)
            .map_err(|error| format!("迁移 v{version} 执行失败并已回滚：{error}"))?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version) VALUES (?1)",
                params![version],
            )
            .map_err(|error| format!("无法记录迁移 v{version}：{error}"))?;
        transaction
            .commit()
            .map_err(|error| format!("迁移 v{version} 提交失败：{error}"))?;
    }

    connection
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .map_err(|error| format!("无法读取当前 schema 版本：{error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrade_preserves_existing_message_order() {
        let mut connection = Connection::open_in_memory().expect("open database");
        connection
            .execute_batch(
                "CREATE TABLE schema_migrations (
                    version INTEGER PRIMARY KEY,
                    applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
                 );",
            )
            .expect("create migration table");
        connection
            .execute_batch(MIGRATIONS[0].1)
            .expect("apply version one schema");
        connection
            .execute("INSERT INTO schema_migrations (version) VALUES (1)", [])
            .expect("mark version one");
        connection
            .execute(
                "INSERT INTO conversations (id) VALUES ('conversation')",
                [],
            )
            .expect("insert conversation");
        connection
            .execute(
                "INSERT INTO messages (id, conversation_id, role, content, created_at)
                 VALUES ('z-first', 'conversation', 'user', 'first', '2026-07-26T00:00:00.000Z')",
                [],
            )
            .expect("insert first message");
        connection
            .execute(
                "INSERT INTO messages (id, conversation_id, role, content, created_at)
                 VALUES ('a-second', 'conversation', 'assistant', 'second', '2026-07-26T00:00:00.000Z')",
                [],
            )
            .expect("insert second message");

        let version = apply(&mut connection).expect("apply version two migration");
        let messages = connection
            .prepare("SELECT content, sequence FROM messages ORDER BY sequence")
            .expect("prepare message query")
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)))
            .expect("query messages")
            .collect::<Result<Vec<_>, _>>()
            .expect("read messages");

        assert_eq!(version, latest_version());
        assert_eq!(
            messages,
            vec![("first".to_string(), 0), ("second".to_string(), 1)]
        );
    }

    #[test]
    fn latest_schema_contains_provider_call_records() {
        let mut connection = Connection::open_in_memory().expect("open database");

        let version = apply(&mut connection).expect("apply migrations");
        let columns = connection
            .prepare("PRAGMA table_info(provider_calls)")
            .expect("prepare provider_calls columns")
            .query_map([], |row| row.get::<_, String>(1))
            .expect("query provider_calls columns")
            .collect::<Result<Vec<_>, _>>()
            .expect("read provider_calls columns");

        assert_eq!(version, 3);
        assert!(columns.contains(&"model".to_string()));
        assert!(columns.contains(&"latency_ms".to_string()));
        assert!(columns.contains(&"failure_category".to_string()));
    }
}
