use rusqlite::{params, OptionalExtension};

use super::Storage;

/// 会话/消息行（自研 Agent 内核会话层）。
#[derive(Debug, Clone)]
pub(crate) struct ConversationRow {
    pub(crate) id: String,
    pub(crate) title: Option<String>,
    pub(crate) updated_at: String,
    pub(crate) last_message_preview: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct MessageRow {
    pub(crate) id: String,
    pub(crate) role: String,
    pub(crate) content: String,
    pub(crate) tool_calls_json: Option<String>,
    pub(crate) created_at: String,
}

/// 生成会话 ID：UTC 时间前缀 + 随机后缀（与历史格式一致，前端无感知）。
pub(crate) fn new_conversation_id() -> String {
    let now = time::OffsetDateTime::now_utc();
    let stamp = now.format(&time::format_description::parse_borrowed::<2>(
        "[year][month][day]_[hour][minute][second]",
    ).expect("static conversation id format")).unwrap_or_else(|_| "unknown".to_string());
    let mut bytes = [0u8; 6];
    getrandom::fill(&mut bytes).expect("crypto random for conversation id");
    let suffix = bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    format!("{stamp}_{suffix}")
}

impl Storage {
    /// 新建会话；key 存在时返回既有会话（幂等复用）。
    pub(crate) fn create_conversation(
        &self,
        key: Option<&str>,
        title: Option<&str>,
    ) -> Result<String, String> {
        let id = new_conversation_id();
        let connection = self.connection();
        connection
            .execute(
                "INSERT INTO conversations (id, key, title) VALUES (?1, ?2, ?3)",
                params![id, key, title],
            )
            .map_err(|error| format!("无法创建会话：{error}"))?;
        Ok(id)
    }

    /// 按窗口会话键复用会话。
    pub(crate) fn resume_conversation(&self, key: &str) -> Result<Option<ConversationRow>, String> {
        let connection = self.connection();
        connection
            .query_row(
                "SELECT id, title, updated_at, last_message_preview
                 FROM conversations WHERE key = ?1 AND archived_at IS NULL",
                params![key],
                |row| {
                    Ok(ConversationRow {
                        id: row.get(0)?,
                        title: row.get(1)?,
                        updated_at: row.get(2)?,
                        last_message_preview: row.get(3)?,
                    })
                },
            )
            .optional()
            .map_err(|error| format!("无法读取会话：{error}"))
    }

    /// 会话列表（未归档，最近更新在前）。
    pub(crate) fn list_conversations(&self, limit: u32) -> Result<Vec<ConversationRow>, String> {
        let connection = self.connection();
        let mut statement = connection
            .prepare(
                "SELECT id, title, updated_at, last_message_preview
                 FROM conversations WHERE archived_at IS NULL
                 ORDER BY updated_at DESC LIMIT ?1",
            )
            .map_err(|error| format!("无法准备会话列表查询：{error}"))?;
        let rows = statement
            .query_map(params![limit as i64], |row| {
                Ok(ConversationRow {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    updated_at: row.get(2)?,
                    last_message_preview: row.get(3)?,
                })
            })
            .map_err(|error| format!("无法执行会话列表查询：{error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("无法读取会话列表：{error}"))?;
        drop(statement);
        Ok(rows)
    }

    /// 会话消息历史（时间正序）。
    pub(crate) fn conversation_history(
        &self,
        conversation_id: &str,
        limit: u32,
    ) -> Result<Vec<MessageRow>, String> {
        let connection = self.connection();
        let mut statement = connection
            .prepare(
                "SELECT id, role, content, tool_calls_json, created_at
                 FROM messages
                 WHERE conversation_id = ?1
                 ORDER BY sequence DESC LIMIT ?2",
            )
            .map_err(|error| format!("无法准备会话历史查询：{error}"))?;
        let mut rows = statement
            .query_map(params![conversation_id, limit as i64], |row| {
                Ok(MessageRow {
                    id: row.get(0)?,
                    role: row.get(1)?,
                    content: row.get(2)?,
                    tool_calls_json: row.get(3)?,
                    created_at: row.get(4)?,
                })
            })
            .map_err(|error| format!("无法执行会话历史查询：{error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("无法读取会话历史：{error}"))?;
        drop(statement);
        rows.reverse();
        Ok(rows)
    }

    /// 追加消息并更新会话时间与预览。
    pub(crate) fn append_message(
        &self,
        conversation_id: &str,
        role: &str,
        content: &str,
        tool_calls_json: Option<&str>,
    ) -> Result<String, String> {
        let id = new_conversation_id();
        let preview = {
            let trimmed = content.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.chars().take(80).collect::<String>())
            }
        };
        let mut connection = self.connection();
        let mut transaction = connection
            .transaction()
            .map_err(|error| format!("无法开启消息写入事务：{error}"))?;
        let sequence: i64 = transaction
            .query_row(
                "SELECT COALESCE(MAX(sequence), -1) + 1
                 FROM messages WHERE conversation_id = ?1",
                params![conversation_id],
                |row| row.get(0),
            )
            .map_err(|error| format!("无法计算消息序号：{error}"))?;
        transaction
            .execute(
                "INSERT INTO messages (id, conversation_id, role, content, sequence, tool_calls_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, conversation_id, role, content, sequence, tool_calls_json],
            )
            .map_err(|error| format!("无法写入消息：{error}"))?;
        transaction
            .execute(
                "UPDATE conversations
                 SET updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
                     last_message_preview = COALESCE(?1, last_message_preview)
                 WHERE id = ?2",
                params![preview, conversation_id],
            )
            .map_err(|error| format!("无法更新会话时间：{error}"))?;
        transaction
            .commit()
            .map_err(|error| format!("无法提交消息写入：{error}"))?;
        Ok(id)
    }

    /// 更新会话标题（AI 命名）。
    pub(crate) fn rename_conversation(&self, conversation_id: &str, title: &str) -> Result<(), String> {
        let connection = self.connection();
        connection
            .execute(
                "UPDATE conversations SET title = ?1 WHERE id = ?2",
                params![title, conversation_id],
            )
            .map_err(|error| format!("无法更新会话标题：{error}"))?;
        Ok(())
    }

    /// 归档会话（列表隐藏，历史保留）。
    pub(crate) fn archive_conversation(&self, conversation_id: &str) -> Result<(), String> {
        let connection = self.connection();
        connection
            .execute(
                "UPDATE conversations
                 SET archived_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                 WHERE id = ?1",
                params![conversation_id],
            )
            .map_err(|error| format!("无法归档会话：{error}"))?;
        Ok(())
    }

    /// 删除会话（级联删除消息）。
    pub(crate) fn delete_conversation(&self, conversation_id: &str) -> Result<(), String> {
        let connection = self.connection();
        connection
            .execute("DELETE FROM conversations WHERE id = ?1", params![conversation_id])
            .map_err(|error| format!("无法删除会话：{error}"))?;
        Ok(())
    }
}
