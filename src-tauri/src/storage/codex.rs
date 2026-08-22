//! Codex 外部编码任务会话记录（codex_sessions 表）。

use rusqlite::params;

use super::Storage;

pub(crate) struct NewCodexSession<'a> {
    pub(crate) conversation_id: &'a str,
    pub(crate) thread_id: &'a str,
    pub(crate) cwd: &'a str,
    pub(crate) model: Option<&'a str>,
    pub(crate) effort: Option<&'a str>,
    pub(crate) task_preview: &'a str,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CodexSessionRow {
    pub(crate) id: String,
    pub(crate) conversation_id: String,
    pub(crate) thread_id: String,
    pub(crate) cwd: String,
    pub(crate) model: Option<String>,
    pub(crate) effort: Option<String>,
    pub(crate) status: String,
    pub(crate) task_preview: String,
    pub(crate) result_text: Option<String>,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
}

impl Storage {
    pub(crate) fn create_codex_session(&self, session: NewCodexSession<'_>) -> Result<String, String> {
        let id = super::conversation::new_conversation_id();
        self.connection()
            .execute(
                "INSERT INTO codex_sessions
                    (id, conversation_id, thread_id, cwd, model, effort, task_preview)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    id,
                    session.conversation_id,
                    session.thread_id,
                    session.cwd,
                    session.model,
                    session.effort,
                    session.task_preview
                ],
            )
            .map_err(|error| format!("无法记录 Codex 会话：{error}"))?;
        Ok(id)
    }

    pub(crate) fn complete_codex_session(
        &self,
        id: &str,
        status: &str,
        result_text: &str,
    ) -> Result<(), String> {
        self.connection()
            .execute(
                "UPDATE codex_sessions
                 SET status = ?2, result_text = ?3,
                     updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                 WHERE id = ?1",
                params![id, status, result_text],
            )
            .map_err(|error| format!("无法更新 Codex 会话：{error}"))?;
        Ok(())
    }

    pub(crate) fn list_codex_sessions(&self, limit: usize) -> Result<Vec<CodexSessionRow>, String> {
        let connection = self.connection();
        let mut statement = connection
            .prepare(
                "SELECT id, conversation_id, thread_id, cwd, model, effort, status,
                        task_preview, result_text, created_at, updated_at
                 FROM codex_sessions ORDER BY updated_at DESC LIMIT ?1",
            )
            .map_err(|error| format!("无法读取 Codex 会话：{error}"))?;
        let rows = statement
            .query_map(params![limit as i64], |row| {
                Ok(CodexSessionRow {
                    id: row.get(0)?,
                    conversation_id: row.get(1)?,
                    thread_id: row.get(2)?,
                    cwd: row.get(3)?,
                    model: row.get(4)?,
                    effort: row.get(5)?,
                    status: row.get(6)?,
                    task_preview: row.get(7)?,
                    result_text: row.get(8)?,
                    created_at: row.get(9)?,
                    updated_at: row.get(10)?,
                })
            })
            .map_err(|error| format!("无法读取 Codex 会话：{error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("无法读取 Codex 会话：{error}"))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn codex_session_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "you-ai-codex-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system time")
                .as_nanos()
        ));
        let storage = crate::storage::Storage::open_in_dir(&dir).expect("open storage");
        let id = storage
            .create_codex_session(super::NewCodexSession {
                conversation_id: "conv-1",
                thread_id: "thread-1",
                cwd: "F:\\proj",
                model: Some("gpt-5.1-codex"),
                effort: Some("high"),
                task_preview: "修复登录页",
            })
            .expect("create codex session");
        storage
            .complete_codex_session(&id, "completed", "修好了")
            .expect("complete codex session");
        let rows = storage.list_codex_sessions(10).expect("list codex sessions");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].thread_id, "thread-1");
        assert_eq!(rows[0].status, "completed");
        assert_eq!(rows[0].result_text.as_deref(), Some("修好了"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
