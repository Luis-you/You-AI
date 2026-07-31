use rusqlite::params;
#[cfg(test)]
use rusqlite::OptionalExtension;

use super::{new_record_id, Storage};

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
    pub(crate) fn begin_provider_call(&self, call: NewProviderCall<'_>) -> Result<String, String> {
        let id = new_record_id()?;
        self.connection()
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
        let updated = self
            .connection()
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
        self.connection()
            .query_row(
                "SELECT status, latency_ms, prompt_tokens, completion_tokens,
                        attempt_count, failure_category
                 FROM provider_calls ORDER BY started_at DESC, rowid DESC LIMIT 1",
                [],
                |row| {
                    Ok(ProviderCallRecord {
                        status: row.get(0)?,
                        latency_ms: row.get(1)?,
                        prompt_tokens: row.get(2)?,
                        completion_tokens: row.get(3)?,
                        attempt_count: row.get(4)?,
                        failure_category: row.get(5)?,
                    })
                },
            )
            .optional()
            .map_err(|error| format!("无法读取最近 Provider 调用记录：{error}"))
    }
}
