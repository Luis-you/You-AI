use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::Serialize;

use super::{new_record_id, Storage};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConversationRecord {
    pub(crate) id: String,
    pub(crate) title: Option<String>,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MessageRecord {
    pub(crate) id: String,
    pub(crate) conversation_id: String,
    pub(crate) role: String,
    pub(crate) content: String,
    pub(crate) status: String,
    pub(crate) kind: String,
    pub(crate) created_at: String,
    pub(crate) model: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct NewMessage<'a> {
    pub(crate) conversation_id: &'a str,
    pub(crate) role: &'a str,
    pub(crate) content: &'a str,
    pub(crate) status: &'a str,
    pub(crate) model: Option<&'a str>,
    pub(crate) prompt_tokens: Option<i64>,
    pub(crate) completion_tokens: Option<i64>,
}

#[derive(Debug, Clone)]
pub(crate) struct CompletedTurn<'a> {
    pub(crate) conversation_id: Option<&'a str>,
    pub(crate) new_conversation_title: &'a str,
    pub(crate) user_content: &'a str,
    pub(crate) assistant_content: &'a str,
    pub(crate) model: &'a str,
    pub(crate) prompt_tokens: Option<i64>,
    pub(crate) completion_tokens: Option<i64>,
}

#[derive(Debug, Clone)]
pub(crate) struct AgentTurn<'a> {
    pub(crate) completed: CompletedTurn<'a>,
    pub(crate) activity: &'a str,
}

#[derive(Debug, Clone)]
pub(crate) struct NewProviderCall<'a> {
    pub(crate) provider: &'a str,
    pub(crate) capability: &'a str,
    pub(crate) model: &'a str,
}

#[derive(Debug, Clone)]
pub(crate) struct ProviderCallCompletion<'a> {
    pub(crate) status: &'a str,
    pub(crate) latency_ms: i64,
    pub(crate) prompt_tokens: Option<i64>,
    pub(crate) completion_tokens: Option<i64>,
    pub(crate) attempt_count: i64,
    pub(crate) http_status: Option<i64>,
    pub(crate) failure_category: Option<&'a str>,
}

#[cfg(test)]
#[derive(Debug, Clone)]
pub(crate) struct ProviderCallRecord {
    pub(crate) status: String,
    pub(crate) latency_ms: Option<i64>,
    pub(crate) prompt_tokens: Option<i64>,
    pub(crate) completion_tokens: Option<i64>,
    pub(crate) attempt_count: i64,
    pub(crate) failure_category: Option<String>,
}

impl Storage {
    #[cfg(test)]
    pub(crate) fn create_conversation(
        &self,
        title: Option<&str>,
    ) -> Result<ConversationRecord, String> {
        let id = new_record_id()?;
        let mut connection = self.connection();
        let transaction = connection
            .transaction()
            .map_err(|error| format!("无法开启会话事务：{error}"))?;
        transaction
            .execute(
                "INSERT INTO conversations (id, title) VALUES (?1, ?2)",
                params![id, title],
            )
            .map_err(|error| format!("无法创建会话：{error}"))?;
        let conversation = read_conversation(&transaction, &id)?
            .ok_or_else(|| "会话创建后立即读取失败。".to_string())?;
        transaction
            .commit()
            .map_err(|error| format!("无法提交会话事务：{error}"))?;
        Ok(conversation)
    }

    pub(crate) fn latest_conversation(&self) -> Result<Option<ConversationRecord>, String> {
        let connection = self.connection();
        connection
            .query_row(
                "SELECT id, title, created_at, updated_at FROM conversations
                 WHERE archived_at IS NULL ORDER BY updated_at DESC, rowid DESC LIMIT 1",
                [],
                map_conversation,
            )
            .optional()
            .map_err(|error| format!("无法读取最近会话：{error}"))
    }

    pub(crate) fn get_conversation(
        &self,
        conversation_id: &str,
    ) -> Result<Option<ConversationRecord>, String> {
        let connection = self.connection();
        connection
            .query_row(
                "SELECT id, title, created_at, updated_at FROM conversations
                 WHERE id = ?1 AND archived_at IS NULL",
                params![conversation_id],
                map_conversation,
            )
            .optional()
            .map_err(|error| format!("无法读取会话：{error}"))
    }

    pub(crate) fn list_conversations(
        &self,
        limit: usize,
    ) -> Result<Vec<ConversationRecord>, String> {
        let limit = limit.clamp(1, 100) as i64;
        let connection = self.connection();
        let mut statement = connection
            .prepare(
                "SELECT id, title, created_at, updated_at FROM conversations
                 WHERE archived_at IS NULL
                 ORDER BY updated_at DESC, rowid DESC LIMIT ?1",
            )
            .map_err(|error| format!("无法查询会话列表：{error}"))?;
        let rows = statement
            .query_map(params![limit], map_conversation)
            .map_err(|error| format!("无法读取会话列表：{error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("会话记录解析失败：{error}"))
    }

    pub(crate) fn delete_conversation(&self, conversation_id: &str) -> Result<bool, String> {
        let mut connection = self.connection();
        let transaction = connection
            .transaction()
            .map_err(|error| format!("无法开启删除会话事务：{error}"))?;
        transaction
            .execute(
                "DELETE FROM memory_candidate_audits WHERE conversation_id = ?1",
                params![conversation_id],
            )
            .map_err(|error| format!("无法清理会话的记忆提炼审计：{error}"))?;
        let deleted = transaction
            .execute(
                "DELETE FROM conversations WHERE id = ?1 AND archived_at IS NULL",
                params![conversation_id],
            )
            .map_err(|error| format!("无法删除会话：{error}"))?;
        transaction
            .commit()
            .map_err(|error| format!("无法提交删除会话事务：{error}"))?;
        Ok(deleted == 1)
    }

    #[cfg(test)]
    pub(crate) fn append_message(&self, message: NewMessage<'_>) -> Result<MessageRecord, String> {
        let id = new_record_id()?;
        let mut connection = self.connection();
        let transaction = connection
            .transaction()
            .map_err(|error| format!("无法开启消息事务：{error}"))?;
        let record = insert_message(&transaction, &id, "chat", &message)?;
        transaction
            .execute(
                "UPDATE conversations
                 SET updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?1",
                params![message.conversation_id],
            )
            .map_err(|error| format!("无法更新会话时间：{error}"))?;

        transaction
            .commit()
            .map_err(|error| format!("无法提交消息事务：{error}"))?;
        Ok(record)
    }

    pub(crate) fn append_completed_turn(
        &self,
        turn: CompletedTurn<'_>,
    ) -> Result<(ConversationRecord, MessageRecord, MessageRecord), String> {
        self.append_turn(turn, "chat", None)
    }

    pub(crate) fn append_agent_turn(
        &self,
        turn: AgentTurn<'_>,
    ) -> Result<(ConversationRecord, MessageRecord, MessageRecord), String> {
        self.append_turn(turn.completed, "agent_reply", Some(turn.activity))
    }

    fn append_turn(
        &self,
        turn: CompletedTurn<'_>,
        assistant_kind: &str,
        agent_activity: Option<&str>,
    ) -> Result<(ConversationRecord, MessageRecord, MessageRecord), String> {
        let user_id = new_record_id()?;
        let assistant_id = new_record_id()?;
        let mut connection = self.connection();
        let transaction = connection
            .transaction()
            .map_err(|error| format!("无法开启回合事务：{error}"))?;

        let conversation_id = match turn.conversation_id {
            Some(conversation_id) => {
                if read_conversation(&transaction, conversation_id)?.is_none() {
                    return Err("当前会话不存在，无法保存本轮对话。".to_string());
                }
                conversation_id.to_string()
            }
            None => {
                let conversation_id = new_record_id()?;
                transaction
                    .execute(
                        "INSERT INTO conversations (id, title) VALUES (?1, ?2)",
                        params![conversation_id, turn.new_conversation_title],
                    )
                    .map_err(|error| format!("无法创建会话：{error}"))?;
                conversation_id
            }
        };

        let user = insert_message(
            &transaction,
            &user_id,
            "chat",
            &NewMessage {
                conversation_id: &conversation_id,
                role: "user",
                content: turn.user_content,
                status: "completed",
                model: None,
                prompt_tokens: None,
                completion_tokens: None,
            },
        )?;
        if let Some(activity) = agent_activity.filter(|activity| !activity.trim().is_empty()) {
            insert_message(
                &transaction,
                &new_record_id()?,
                "agent_activity",
                &NewMessage {
                    conversation_id: &conversation_id,
                    role: "system",
                    content: activity,
                    status: "completed",
                    model: None,
                    prompt_tokens: None,
                    completion_tokens: None,
                },
            )?;
        }
        let assistant = insert_message(
            &transaction,
            &assistant_id,
            assistant_kind,
            &NewMessage {
                conversation_id: &conversation_id,
                role: "assistant",
                content: turn.assistant_content,
                status: "completed",
                model: Some(turn.model),
                prompt_tokens: turn.prompt_tokens,
                completion_tokens: turn.completion_tokens,
            },
        )?;
        transaction
            .execute(
                "UPDATE conversations
                 SET updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?1",
                params![conversation_id],
            )
            .map_err(|error| format!("无法更新会话时间：{error}"))?;
        let conversation = read_conversation(&transaction, &conversation_id)?
            .ok_or_else(|| "会话保存后立即读取失败。".to_string())?;
        transaction
            .commit()
            .map_err(|error| format!("无法提交完整回合：{error}"))?;

        Ok((conversation, user, assistant))
    }

    pub(crate) fn list_messages(
        &self,
        conversation_id: &str,
    ) -> Result<Vec<MessageRecord>, String> {
        let connection = self.connection();
        let mut statement = connection
            .prepare(
                "SELECT id, conversation_id, role, content, status, kind, created_at, model
                 FROM messages WHERE conversation_id = ?1 ORDER BY sequence",
            )
            .map_err(|error| format!("无法查询消息：{error}"))?;
        let rows = statement
            .query_map(params![conversation_id], map_message)
            .map_err(|error| format!("无法读取消息：{error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("消息记录解析失败：{error}"))
    }

    pub(crate) fn begin_provider_call(&self, call: NewProviderCall<'_>) -> Result<String, String> {
        let id = new_record_id()?;
        let connection = self.connection();
        connection
            .execute(
                "INSERT INTO provider_calls (id, provider, capability, model)
                 VALUES (?1, ?2, ?3, ?4)",
                params![id, call.provider, call.capability, call.model],
            )
            .map_err(|error| format!("无法创建 Provider 调用记录：{error}"))?;
        Ok(id)
    }

    pub(crate) fn finish_provider_call(
        &self,
        id: &str,
        completion: ProviderCallCompletion<'_>,
    ) -> Result<(), String> {
        let connection = self.connection();
        let updated = connection
            .execute(
                "UPDATE provider_calls
                 SET status = ?2,
                     completed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
                     latency_ms = ?3,
                     prompt_tokens = ?4,
                     completion_tokens = ?5,
                     attempt_count = ?6,
                     http_status = ?7,
                     failure_category = ?8
                 WHERE id = ?1 AND status = 'started'",
                params![
                    id,
                    completion.status,
                    completion.latency_ms,
                    completion.prompt_tokens,
                    completion.completion_tokens,
                    completion.attempt_count,
                    completion.http_status,
                    completion.failure_category,
                ],
            )
            .map_err(|error| format!("无法完成 Provider 调用记录：{error}"))?;
        if updated != 1 {
            return Err("Provider 调用记录不存在或已经结束。".to_string());
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn latest_provider_call(&self) -> Result<Option<ProviderCallRecord>, String> {
        let connection = self.connection();
        connection
            .query_row(
                "SELECT status, latency_ms, prompt_tokens, completion_tokens,
                        attempt_count, failure_category
                 FROM provider_calls ORDER BY started_at DESC, rowid DESC LIMIT 1",
                [],
                map_provider_call,
            )
            .optional()
            .map_err(|error| format!("无法读取最近 Provider 调用记录：{error}"))
    }
}

fn read_conversation(
    connection: &Connection,
    id: &str,
) -> Result<Option<ConversationRecord>, String> {
    connection
        .query_row(
            "SELECT id, title, created_at, updated_at FROM conversations WHERE id = ?1",
            params![id],
            map_conversation,
        )
        .optional()
        .map_err(|error| format!("无法读取会话：{error}"))
}

fn insert_message(
    transaction: &Transaction<'_>,
    id: &str,
    kind: &str,
    message: &NewMessage<'_>,
) -> Result<MessageRecord, String> {
    transaction
        .execute(
            "INSERT INTO messages
                (id, conversation_id, role, content, status, kind, model, prompt_tokens, completion_tokens, sequence)
             VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9,
                COALESCE((SELECT MAX(sequence) + 1 FROM messages WHERE conversation_id = ?2), 0)
             )",
            params![
                id,
                message.conversation_id,
                message.role,
                message.content,
                message.status,
                kind,
                message.model,
                message.prompt_tokens,
                message.completion_tokens,
            ],
        )
        .map_err(|error| format!("无法写入消息：{error}"))?;
    transaction
        .query_row(
            "SELECT id, conversation_id, role, content, status, kind, created_at, model
             FROM messages WHERE id = ?1",
            params![id],
            map_message,
        )
        .map_err(|error| format!("消息写入后读取失败：{error}"))
}

fn map_conversation(row: &rusqlite::Row<'_>) -> rusqlite::Result<ConversationRecord> {
    Ok(ConversationRecord {
        id: row.get(0)?,
        title: row.get(1)?,
        created_at: row.get(2)?,
        updated_at: row.get(3)?,
    })
}

fn map_message(row: &rusqlite::Row<'_>) -> rusqlite::Result<MessageRecord> {
    Ok(MessageRecord {
        id: row.get(0)?,
        conversation_id: row.get(1)?,
        role: row.get(2)?,
        content: row.get(3)?,
        status: row.get(4)?,
        kind: row.get(5)?,
        created_at: row.get(6)?,
        model: row.get(7)?,
    })
}

#[cfg(test)]
fn map_provider_call(row: &rusqlite::Row<'_>) -> rusqlite::Result<ProviderCallRecord> {
    Ok(ProviderCallRecord {
        status: row.get(0)?,
        latency_ms: row.get(1)?,
        prompt_tokens: row.get(2)?,
        completion_tokens: row.get(3)?,
        attempt_count: row.get(4)?,
        failure_category: row.get(5)?,
    })
}
