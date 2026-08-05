use rusqlite::{params, Connection};

/// 正式 schema 迁移。每个版本必须保持可重复跳过，并在单独事务中提交。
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
    (
        4,
        "
        CREATE TABLE memory_items (
            id TEXT PRIMARY KEY
                CHECK (length(id) BETWEEN 1 AND 64),
            type TEXT NOT NULL
                CHECK (type IN ('episodic', 'semantic', 'procedural', 'relationship')),
            content TEXT NOT NULL
                CHECK (length(trim(content)) > 0 AND length(content) <= 8000),
            subject TEXT NOT NULL
                CHECK (length(trim(subject)) > 0 AND length(subject) <= 256),
            source_event_id TEXT
                CHECK (source_event_id IS NULL OR length(source_event_id) BETWEEN 1 AND 128),
            confidence REAL NOT NULL
                CHECK (typeof(confidence) IN ('real', 'integer') AND confidence BETWEEN 0.0 AND 1.0),
            importance REAL NOT NULL
                CHECK (typeof(importance) IN ('real', 'integer') AND importance BETWEEN 0.0 AND 1.0),
            sensitivity TEXT NOT NULL
                CHECK (sensitivity IN ('normal', 'sensitive', 'restricted')),
            valid_from TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
                CHECK (julianday(valid_from) IS NOT NULL),
            valid_to TEXT
                CHECK (valid_to IS NULL OR julianday(valid_to) IS NOT NULL),
            supersedes_id TEXT REFERENCES memory_items(id) ON DELETE RESTRICT,
            last_recalled_at TEXT
                CHECK (last_recalled_at IS NULL OR julianday(last_recalled_at) IS NOT NULL),
            status TEXT NOT NULL DEFAULT 'active'
                CHECK (status IN ('active', 'superseded', 'deleted')),
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            deleted_at TEXT
                CHECK (deleted_at IS NULL OR julianday(deleted_at) IS NOT NULL),
            CHECK (valid_to IS NULL OR julianday(valid_to) >= julianday(valid_from)),
            CHECK (supersedes_id IS NULL OR supersedes_id <> id),
            CHECK (
                (status = 'deleted' AND deleted_at IS NOT NULL)
                OR (status <> 'deleted' AND deleted_at IS NULL)
            )
        );

        CREATE INDEX idx_memory_items_active
            ON memory_items(status, type, subject, valid_from DESC);
        CREATE INDEX idx_memory_items_supersedes
            ON memory_items(supersedes_id);

        CREATE TABLE memory_versions (
            id TEXT PRIMARY KEY
                CHECK (length(id) BETWEEN 1 AND 64),
            memory_id TEXT NOT NULL REFERENCES memory_items(id) ON DELETE RESTRICT,
            version INTEGER NOT NULL CHECK (version > 0),
            operation TEXT NOT NULL
                CHECK (operation IN ('created', 'superseded', 'deleted')),
            type TEXT NOT NULL
                CHECK (type IN ('episodic', 'semantic', 'procedural', 'relationship')),
            content TEXT NOT NULL
                CHECK (length(trim(content)) > 0 AND length(content) <= 8000),
            subject TEXT NOT NULL
                CHECK (length(trim(subject)) > 0 AND length(subject) <= 256),
            source_event_id TEXT
                CHECK (source_event_id IS NULL OR length(source_event_id) BETWEEN 1 AND 128),
            confidence REAL NOT NULL CHECK (confidence BETWEEN 0.0 AND 1.0),
            importance REAL NOT NULL CHECK (importance BETWEEN 0.0 AND 1.0),
            sensitivity TEXT NOT NULL
                CHECK (sensitivity IN ('normal', 'sensitive', 'restricted')),
            valid_from TEXT NOT NULL CHECK (julianday(valid_from) IS NOT NULL),
            valid_to TEXT CHECK (valid_to IS NULL OR julianday(valid_to) IS NOT NULL),
            supersedes_id TEXT,
            status TEXT NOT NULL
                CHECK (status IN ('active', 'superseded', 'deleted')),
            change_reason TEXT
                CHECK (change_reason IS NULL OR length(trim(change_reason)) BETWEEN 1 AND 512),
            recorded_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            UNIQUE (memory_id, version),
            CHECK (valid_to IS NULL OR julianday(valid_to) >= julianday(valid_from))
        );

        CREATE INDEX idx_memory_versions_memory
            ON memory_versions(memory_id, version);
        ",
    ),
    (
        5,
        "
        ALTER TABLE memory_items ADD COLUMN canonical_key TEXT
            CHECK (canonical_key IS NULL OR length(canonical_key) BETWEEN 1 AND 32768);

        -- 旧版允许重复记忆。保留全部原始记录，但只为每组有效重复项中最早的
        -- 记录补写键；其他记录保持 NULL，避免升级因唯一索引失败。
        UPDATE memory_items AS current
        SET canonical_key = lower(trim(current.type)) || char(31) || lower(trim(current.subject)) || char(31) || lower(trim(current.content))
        WHERE current.status <> 'active'
           OR NOT EXISTS (
                SELECT 1
                FROM memory_items AS earlier
                WHERE earlier.status = 'active'
                  AND lower(trim(earlier.type)) = lower(trim(current.type))
                  AND lower(trim(earlier.subject)) = lower(trim(current.subject))
                  AND lower(trim(earlier.content)) = lower(trim(current.content))
                  AND (
                      earlier.created_at < current.created_at
                      OR (earlier.created_at = current.created_at AND earlier.rowid < current.rowid)
                  )
           );

        CREATE UNIQUE INDEX idx_memory_items_active_canonical
            ON memory_items(canonical_key)
            WHERE status = 'active' AND canonical_key IS NOT NULL;

        CREATE TABLE memory_candidate_audits (
            id TEXT PRIMARY KEY
                CHECK (length(id) BETWEEN 1 AND 64),
            conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE RESTRICT,
            source_user_message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE RESTRICT,
            source_assistant_message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE RESTRICT,
            memory_id TEXT REFERENCES memory_items(id) ON DELETE RESTRICT,
            decision TEXT NOT NULL CHECK (decision IN (
                'accepted', 'rejected_sensitive', 'rejected_policy',
                'rejected_duplicate', 'rejected_invalid', 'failed'
            )),
            reason_code TEXT NOT NULL
                CHECK (length(reason_code) BETWEEN 1 AND 64),
            extractor TEXT NOT NULL
                CHECK (extractor IN ('local_rule', 'mimo')),
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            CHECK (
                (decision = 'accepted' AND memory_id IS NOT NULL)
                OR (decision <> 'accepted' AND memory_id IS NULL)
            )
        );

        CREATE INDEX idx_memory_candidate_audits_source
            ON memory_candidate_audits(conversation_id, created_at DESC);
        ",
    ),
    (
        6,
        "
        CREATE VIRTUAL TABLE memory_fts USING fts5(
            memory_id UNINDEXED,
            subject,
            content,
            search_terms,
            tokenize = 'unicode61 remove_diacritics 2'
        );
        ",
    ),
    (
        7,
        "
        CREATE TABLE memory_embeddings (
            memory_id TEXT PRIMARY KEY REFERENCES memory_items(id) ON DELETE RESTRICT,
            model_id TEXT NOT NULL
                CHECK (length(model_id) BETWEEN 1 AND 128),
            source_updated_at TEXT NOT NULL
                CHECK (julianday(source_updated_at) IS NOT NULL),
            vector_rowid INTEGER NOT NULL UNIQUE,
            indexed_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
                CHECK (julianday(indexed_at) IS NOT NULL)
        );

        CREATE INDEX idx_memory_embeddings_model
            ON memory_embeddings(model_id, source_updated_at);

        CREATE VIRTUAL TABLE memory_vec USING vec0(
            embedding float[1024],
            +memory_id TEXT
        );
        ",
    ),
    (
        8,
        "
        CREATE TABLE memory_deletion_audits (
            id TEXT PRIMARY KEY
                CHECK (length(id) BETWEEN 1 AND 64),
            requested_memory_id TEXT NOT NULL
                CHECK (length(requested_memory_id) BETWEEN 1 AND 64),
            reason_code TEXT NOT NULL
                CHECK (reason_code = 'user_requested'),
            deleted_item_count INTEGER NOT NULL CHECK (deleted_item_count > 0),
            deleted_version_count INTEGER NOT NULL CHECK (deleted_version_count >= 0),
            deleted_candidate_audit_count INTEGER NOT NULL
                CHECK (deleted_candidate_audit_count >= 0),
            deleted_search_index_count INTEGER NOT NULL
                CHECK (deleted_search_index_count >= 0),
            deleted_vector_count INTEGER NOT NULL CHECK (deleted_vector_count >= 0),
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        );

        CREATE INDEX idx_memory_deletion_audits_created_at
            ON memory_deletion_audits(created_at DESC);
        ",
    ),
    (
        9,
        "
        ALTER TABLE memory_candidate_audits RENAME TO memory_candidate_audits_v8;

        CREATE TABLE memory_candidate_audits (
            id TEXT PRIMARY KEY
                CHECK (length(id) BETWEEN 1 AND 64),
            conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE RESTRICT,
            source_user_message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE RESTRICT,
            source_assistant_message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE RESTRICT,
            memory_id TEXT REFERENCES memory_items(id) ON DELETE RESTRICT,
            decision TEXT NOT NULL CHECK (decision IN (
                'accepted', 'rejected_sensitive', 'rejected_policy',
                'rejected_duplicate', 'rejected_invalid', 'failed'
            )),
            reason_code TEXT NOT NULL
                CHECK (length(reason_code) BETWEEN 1 AND 64),
            extractor TEXT NOT NULL
                CHECK (extractor IN ('local_rule', 'mimo', 'openai_compatible')),
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            CHECK (
                (decision = 'accepted' AND memory_id IS NOT NULL)
                OR (decision <> 'accepted' AND memory_id IS NULL)
            )
        );

        INSERT INTO memory_candidate_audits (
            id, conversation_id, source_user_message_id, source_assistant_message_id,
            memory_id, decision, reason_code, extractor, created_at
        )
        SELECT id, conversation_id, source_user_message_id, source_assistant_message_id,
               memory_id, decision, reason_code, extractor, created_at
        FROM memory_candidate_audits_v8;

        DROP TABLE memory_candidate_audits_v8;

        CREATE INDEX idx_memory_candidate_audits_source
            ON memory_candidate_audits(conversation_id, created_at DESC);
        ",
    ),
    (
        10,
        "
        CREATE TABLE relationship_state (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            trust REAL NOT NULL CHECK (typeof(trust) IN ('real', 'integer') AND trust BETWEEN 0.0 AND 1.0),
            familiarity REAL NOT NULL CHECK (typeof(familiarity) IN ('real', 'integer') AND familiarity BETWEEN 0.0 AND 1.0),
            fatigue REAL NOT NULL CHECK (typeof(fatigue) IN ('real', 'integer') AND fatigue BETWEEN 0.0 AND 1.0),
            curiosity REAL NOT NULL CHECK (typeof(curiosity) IN ('real', 'integer') AND curiosity BETWEEN 0.0 AND 1.0),
            updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= 0),
            last_source TEXT NOT NULL CHECK (last_source IN (
                'initial', 'warmth', 'embarrassment', 'delight', 'concern', 'frustration'
            ))
        );
        ",
    ),
    (
        11,
        "
        ALTER TABLE messages ADD COLUMN kind TEXT NOT NULL DEFAULT 'chat'
            CHECK (kind IN ('chat', 'agent_activity', 'agent_reply'));

        CREATE INDEX idx_messages_conversation_kind_sequence
            ON messages(conversation_id, kind, sequence);
        ",
    ),
    (
        12,
        "
        ALTER TABLE memory_candidate_audits RENAME TO memory_candidate_audits_v11;

        CREATE TABLE memory_candidate_audits (
            id TEXT PRIMARY KEY
                CHECK (length(id) BETWEEN 1 AND 64),
            hermes_session_id TEXT
                CHECK (hermes_session_id IS NULL OR length(hermes_session_id) BETWEEN 1 AND 128),
            conversation_id TEXT
                CHECK (conversation_id IS NULL OR length(conversation_id) BETWEEN 1 AND 64),
            source_user_message_id TEXT
                CHECK (source_user_message_id IS NULL OR length(source_user_message_id) BETWEEN 1 AND 64),
            source_assistant_message_id TEXT
                CHECK (source_assistant_message_id IS NULL OR length(source_assistant_message_id) BETWEEN 1 AND 64),
            memory_id TEXT REFERENCES memory_items(id) ON DELETE RESTRICT,
            decision TEXT NOT NULL CHECK (decision IN (
                'accepted', 'rejected_sensitive', 'rejected_policy',
                'rejected_duplicate', 'rejected_invalid', 'failed'
            )),
            reason_code TEXT NOT NULL
                CHECK (length(reason_code) BETWEEN 1 AND 64),
            extractor TEXT NOT NULL
                CHECK (extractor IN ('local_rule', 'mimo', 'openai_compatible')),
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            CHECK (
                (decision = 'accepted' AND memory_id IS NOT NULL)
                OR (decision <> 'accepted' AND memory_id IS NULL)
            )
        );

        INSERT INTO memory_candidate_audits (
            id, hermes_session_id, conversation_id, source_user_message_id,
            source_assistant_message_id, memory_id, decision, reason_code,
            extractor, created_at
        )
        SELECT
            id, NULL, conversation_id, source_user_message_id,
            source_assistant_message_id, memory_id, decision, reason_code,
            extractor, created_at
        FROM memory_candidate_audits_v11;

        DROP TABLE memory_candidate_audits_v11;

        CREATE INDEX idx_memory_candidate_audits_hermes_session
            ON memory_candidate_audits(hermes_session_id, created_at DESC);
        CREATE INDEX idx_memory_candidate_audits_conversation
            ON memory_candidate_audits(conversation_id, created_at DESC);

        CREATE TABLE memory_recall_events (
            id TEXT PRIMARY KEY
                CHECK (length(id) BETWEEN 1 AND 64),
            hermes_session_id TEXT NOT NULL
                CHECK (length(hermes_session_id) BETWEEN 1 AND 128),
            memory_id TEXT NOT NULL REFERENCES memory_items(id) ON DELETE RESTRICT,
            recalled_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
                CHECK (julianday(recalled_at) IS NOT NULL),
            UNIQUE (hermes_session_id, memory_id)
        );

        CREATE INDEX idx_memory_recall_events_memory
            ON memory_recall_events(memory_id, recalled_at DESC);
        ",
    ),
    (
        13,
        "
        -- 自研 Agent 内核（rig）会话层：conversations/messages 表从早期设计复活并扩展。
        -- conversations.key：前端窗口会话键（pet/detail），用于会话复用；
        -- last_message_preview：会话列表预览。
        ALTER TABLE conversations ADD COLUMN key TEXT;
        CREATE UNIQUE INDEX idx_conversations_key
            ON conversations(key) WHERE key IS NOT NULL;
        ALTER TABLE conversations ADD COLUMN last_message_preview TEXT;

        -- messages 重建：role 增加 'agent'（工具活动消息），新增 tool_calls_json
        -- （工具调用记录，供前端活动卡渲染）。
        ALTER TABLE messages RENAME TO messages_v12;

        CREATE TABLE messages (
            id TEXT PRIMARY KEY,
            conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
            role TEXT NOT NULL CHECK (role IN ('user', 'assistant', 'agent', 'system')),
            content TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'completed'
                CHECK (status IN ('completed', 'cancelled', 'failed')),
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            model TEXT,
            prompt_tokens INTEGER,
            completion_tokens INTEGER,
            sequence INTEGER NOT NULL DEFAULT 0,
            kind TEXT NOT NULL DEFAULT 'chat'
                CHECK (kind IN ('chat', 'agent_activity', 'agent_reply')),
            tool_calls_json TEXT
        );

        INSERT INTO messages (
            id, conversation_id, role, content, status, created_at,
            model, prompt_tokens, completion_tokens, sequence, kind
        )
        SELECT
            id, conversation_id, role, content, status, created_at,
            model, prompt_tokens, completion_tokens, sequence, kind
        FROM messages_v12;

        DROP TABLE messages_v12;

        CREATE INDEX idx_messages_conversation
            ON messages(conversation_id, created_at);
        CREATE UNIQUE INDEX idx_messages_conversation_sequence
            ON messages(conversation_id, sequence);
        CREATE INDEX idx_messages_conversation_kind_sequence
            ON messages(conversation_id, kind, sequence);
        ",
    ),
    (
        14,
        "
        -- 定时任务自有存储（替代 Hermes jobs API）：桌面端自调度 + 自投递。
        CREATE TABLE cron_jobs (
            id TEXT PRIMARY KEY,
            name TEXT,
            prompt TEXT NOT NULL,
            schedule_kind TEXT NOT NULL
                CHECK (schedule_kind IN ('once', 'interval', 'daily')),
            schedule_value TEXT NOT NULL,
            enabled INTEGER NOT NULL DEFAULT 1,
            next_run_at TEXT,
            last_run_at TEXT,
            last_status TEXT,
            created_at TEXT NOT NULL
                DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        );
        CREATE INDEX idx_cron_jobs_enabled_next
            ON cron_jobs(enabled, next_run_at);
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
        super::super::register_vec_extension().expect("register sqlite-vec extension");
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
            .execute("INSERT INTO conversations (id) VALUES ('conversation')", [])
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
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })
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
    fn latest_schema_contains_provider_and_memory_records() {
        super::super::register_vec_extension().expect("register sqlite-vec extension");
        let mut connection = Connection::open_in_memory().expect("open database");

        let version = apply(&mut connection).expect("apply migrations");
        let columns = connection
            .prepare("PRAGMA table_info(provider_calls)")
            .expect("prepare provider_calls columns")
            .query_map([], |row| row.get::<_, String>(1))
            .expect("query provider_calls columns")
            .collect::<Result<Vec<_>, _>>()
            .expect("read provider_calls columns");

        let message_columns = connection
            .prepare("PRAGMA table_info(messages)")
            .expect("prepare messages columns")
            .query_map([], |row| row.get::<_, String>(1))
            .expect("query messages columns")
            .collect::<Result<Vec<_>, _>>()
            .expect("read messages columns");

        let memory_columns = connection
            .prepare("PRAGMA table_info(memory_items)")
            .expect("prepare memory_items columns")
            .query_map([], |row| row.get::<_, String>(1))
            .expect("query memory_items columns")
            .collect::<Result<Vec<_>, _>>()
            .expect("read memory_items columns");

        let candidate_columns = connection
            .prepare("PRAGMA table_info(memory_candidate_audits)")
            .expect("prepare memory_candidate_audits columns")
            .query_map([], |row| row.get::<_, String>(1))
            .expect("query memory_candidate_audits columns")
            .collect::<Result<Vec<_>, _>>()
            .expect("read memory_candidate_audits columns");

        let deletion_audit_columns = connection
            .prepare("PRAGMA table_info(memory_deletion_audits)")
            .expect("prepare deletion audit columns")
            .query_map([], |row| row.get::<_, String>(1))
            .expect("query deletion audit columns")
            .collect::<Result<Vec<_>, _>>()
            .expect("read deletion audit columns");

        let relationship_columns = connection
            .prepare("PRAGMA table_info(relationship_state)")
            .expect("prepare relationship_state columns")
            .query_map([], |row| row.get::<_, String>(1))
            .expect("query relationship_state columns")
            .collect::<Result<Vec<_>, _>>()
            .expect("read relationship_state columns");

        assert_eq!(version, 14);
        assert!(columns.contains(&"model".to_string()));
        assert!(message_columns.contains(&"kind".to_string()));
        assert!(message_columns.contains(&"tool_calls_json".to_string()));
        assert!(columns.contains(&"latency_ms".to_string()));
        assert!(columns.contains(&"failure_category".to_string()));
        assert!(memory_columns.contains(&"supersedes_id".to_string()));
        assert!(memory_columns.contains(&"deleted_at".to_string()));
        assert!(memory_columns.contains(&"canonical_key".to_string()));
        assert!(candidate_columns.contains(&"decision".to_string()));
        assert!(candidate_columns.contains(&"hermes_session_id".to_string()));
        assert!(candidate_columns.contains(&"source_user_message_id".to_string()));
        assert!(deletion_audit_columns.contains(&"requested_memory_id".to_string()));

        // v13：会话键/预览 + 消息工具调用列 + role 支持 agent
        let conversation_columns = connection
            .prepare("PRAGMA table_info(conversations)")
            .expect("prepare conversations columns")
            .query_map([], |row| row.get::<_, String>(1))
            .expect("query conversations columns")
            .collect::<Result<Vec<_>, _>>()
            .expect("read conversations columns");
        assert!(conversation_columns.contains(&"key".to_string()));
        assert!(conversation_columns.contains(&"last_message_preview".to_string()));
        let role_check: String = connection
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type='table' AND name='messages'",
                [],
                |row| row.get(0),
            )
            .expect("read messages schema");
        assert!(role_check.contains("'agent'"), "messages.role 应允许 agent");
        assert!(role_check.contains("tool_calls_json"));
        assert!(deletion_audit_columns.contains(&"deleted_item_count".to_string()));
        assert!(!deletion_audit_columns.contains(&"content".to_string()));
        assert!(!deletion_audit_columns.contains(&"subject".to_string()));
        assert!(relationship_columns.contains(&"trust".to_string()));
        assert!(relationship_columns.contains(&"familiarity".to_string()));
        assert!(relationship_columns.contains(&"last_source".to_string()));
        let recall_columns = connection
            .prepare("PRAGMA table_info(memory_recall_events)")
            .expect("prepare memory_recall_events columns")
            .query_map([], |row| row.get::<_, String>(1))
            .expect("query memory_recall_events columns")
            .collect::<Result<Vec<_>, _>>()
            .expect("read memory_recall_events columns");
        assert!(recall_columns.contains(&"hermes_session_id".to_string()));
        assert!(recall_columns.contains(&"memory_id".to_string()));
        assert!(connection
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'memory_fts'",
                [],
                |row| row.get::<_, String>(0),
            )
            .expect("read memory fts schema")
            .contains("fts5"));
        assert!(connection
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'memory_vec'",
                [],
                |row| row.get::<_, String>(0),
            )
            .expect("read memory vector schema")
            .contains("vec0"));
        assert_eq!(
            connection
                .query_row("SELECT COUNT(*) FROM memory_versions", [], |row| row
                    .get::<_, i64>(0))
                .expect("query memory versions"),
            0
        );
    }

    #[test]
    fn version_nine_preserves_audits_and_accepts_openai_compatible_extractor() {
        super::super::register_vec_extension().expect("register sqlite-vec extension");
        let mut connection = Connection::open_in_memory().expect("open database");
        connection
            .execute_batch(
                "CREATE TABLE schema_migrations (
                    version INTEGER PRIMARY KEY,
                    applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
                 );",
            )
            .expect("create migration table");
        for (version, sql) in MIGRATIONS.iter().take(8) {
            connection
                .execute_batch(sql)
                .expect("apply pre-version-nine schema");
            connection
                .execute(
                    "INSERT INTO schema_migrations (version) VALUES (?1)",
                    params![version],
                )
                .expect("mark pre-version-nine migration");
        }
        connection
            .execute("INSERT INTO conversations (id) VALUES ('conversation')", [])
            .expect("insert conversation");
        connection
            .execute(
                "INSERT INTO messages (id, conversation_id, role, content, sequence)
                 VALUES ('user', 'conversation', 'user', 'preference', 0),
                        ('assistant', 'conversation', 'assistant', 'acknowledged', 1)",
                [],
            )
            .expect("insert source messages");
        connection
            .execute(
                "INSERT INTO memory_candidate_audits (
                    id, conversation_id, source_user_message_id, source_assistant_message_id,
                    decision, reason_code, extractor
                 ) VALUES (
                    'legacy-audit', 'conversation', 'user', 'assistant',
                    'failed', 'provider_request_failed', 'mimo'
                 )",
                [],
            )
            .expect("insert legacy audit");

        assert_eq!(
            apply(&mut connection).expect("upgrade to version nine"),
            latest_version()
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT extractor FROM memory_candidate_audits WHERE id = 'legacy-audit'",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .expect("read preserved audit"),
            "mimo"
        );
        connection
            .execute(
                "INSERT INTO memory_candidate_audits (
                    id, conversation_id, source_user_message_id, source_assistant_message_id,
                    decision, reason_code, extractor
                 ) VALUES (
                    'new-audit', 'conversation', 'user', 'assistant',
                    'failed', 'provider_request_failed', 'openai_compatible'
                 )",
                [],
            )
            .expect("insert openai-compatible audit");
    }

    #[test]
    fn version_five_upgrade_preserves_existing_duplicate_memories() {
        super::super::register_vec_extension().expect("register sqlite-vec extension");
        let mut connection = Connection::open_in_memory().expect("open database");
        connection
            .execute_batch(
                "CREATE TABLE schema_migrations (
                    version INTEGER PRIMARY KEY,
                    applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
                 );",
            )
            .expect("create migration table");
        for (version, sql) in MIGRATIONS.iter().take(4) {
            connection
                .execute_batch(sql)
                .expect("apply pre-version-five schema");
            connection
                .execute(
                    "INSERT INTO schema_migrations (version) VALUES (?1)",
                    params![version],
                )
                .expect("mark pre-version-five migration");
        }
        for id in ["memory-one", "memory-two"] {
            connection
                .execute(
                    "INSERT INTO memory_items (
                        id, type, content, subject, confidence, importance, sensitivity
                     ) VALUES (?1, 'semantic', '用户偏好简洁回复。', '回复风格', 0.9, 0.7, 'normal')",
                    params![id],
                )
                .expect("insert legacy duplicate memory");
        }

        assert_eq!(
            apply(&mut connection).expect("upgrade to latest version"),
            latest_version()
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT COUNT(*) FROM memory_items
                     WHERE status = 'active' AND canonical_key IS NOT NULL",
                    [],
                    |row| row.get::<_, i64>(0),
                )
                .expect("count canonical legacy memory"),
            1
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT COUNT(*) FROM memory_items
                     WHERE status = 'active' AND canonical_key IS NULL",
                    [],
                    |row| row.get::<_, i64>(0),
                )
                .expect("count preserved duplicate memory"),
            1
        );
    }
}
