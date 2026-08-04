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

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UsageStatsView {
    pub(crate) total_calls: i64,
    pub(crate) completed_calls: i64,
    pub(crate) failed_calls: i64,
    pub(crate) cancelled_calls: i64,
    pub(crate) prompt_tokens: i64,
    pub(crate) completion_tokens: i64,
    pub(crate) avg_latency_ms: Option<f64>,
    pub(crate) by_capability: Vec<UsageBreakdownRow>,
    pub(crate) by_model: Vec<UsageBreakdownRow>,
    pub(crate) by_day: Vec<UsageDayRow>,
    pub(crate) failure_categories: Vec<UsageFailureRow>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UsageBreakdownRow {
    pub(crate) name: String,
    pub(crate) calls: i64,
    pub(crate) failed_calls: i64,
    pub(crate) prompt_tokens: i64,
    pub(crate) completion_tokens: i64,
    pub(crate) avg_latency_ms: Option<f64>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UsageDayRow {
    pub(crate) day: String,
    pub(crate) calls: i64,
    pub(crate) failed_calls: i64,
    pub(crate) prompt_tokens: i64,
    pub(crate) completion_tokens: i64,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UsageFailureRow {
    pub(crate) category: String,
    pub(crate) calls: i64,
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

    /// 用量统计只聚合已结束的调用（completed / cancelled / failed）。
    /// 启动后未收尾的 `started` 记录不参与统计，避免崩溃残留污染计数。
    pub(crate) fn usage_stats(&self) -> Result<UsageStatsView, String> {
        let summary = self
            .connection()
            .query_row(
                "SELECT COUNT(*),
                        COALESCE(SUM(CASE WHEN status = 'completed' THEN 1 ELSE 0 END), 0),
                        COALESCE(SUM(CASE WHEN status = 'failed' THEN 1 ELSE 0 END), 0),
                        COALESCE(SUM(CASE WHEN status = 'cancelled' THEN 1 ELSE 0 END), 0),
                        COALESCE(SUM(prompt_tokens), 0),
                        COALESCE(SUM(completion_tokens), 0),
                        AVG(CASE WHEN status = 'completed' THEN latency_ms END)
                 FROM provider_calls WHERE status != 'started'",
                [],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, Option<f64>>(6)?,
                    ))
                },
            )
            .map_err(|error| format!("无法统计 Provider 调用汇总：{error}"))?;

        let by_capability = self.usage_breakdown("capability")?;
        let by_model = self.usage_breakdown("model")?;
        let by_day = self.usage_by_day()?;
        let failure_categories = self.usage_failure_categories()?;

        Ok(UsageStatsView {
            total_calls: summary.0,
            completed_calls: summary.1,
            failed_calls: summary.2,
            cancelled_calls: summary.3,
            prompt_tokens: summary.4,
            completion_tokens: summary.5,
            avg_latency_ms: summary.6,
            by_capability,
            by_model,
            by_day,
            failure_categories,
        })
    }

    fn usage_breakdown(&self, column: &str) -> Result<Vec<UsageBreakdownRow>, String> {
        let query = format!(
            "SELECT {column},
                    COUNT(*),
                    COALESCE(SUM(CASE WHEN status = 'failed' THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(prompt_tokens), 0),
                    COALESCE(SUM(completion_tokens), 0),
                    AVG(CASE WHEN status = 'completed' THEN latency_ms END)
             FROM provider_calls WHERE status != 'started'
             GROUP BY {column} ORDER BY COUNT(*) DESC"
        );
        let connection = self.connection();
        let mut statement = connection
            .prepare(&query)
            .map_err(|error| format!("无法准备用量统计查询：{error}"))?;
        let rows = statement
            .query_map([], |row| {
                Ok(UsageBreakdownRow {
                    name: row.get(0)?,
                    calls: row.get(1)?,
                    failed_calls: row.get(2)?,
                    prompt_tokens: row.get(3)?,
                    completion_tokens: row.get(4)?,
                    avg_latency_ms: row.get(5)?,
                })
            })
            .map_err(|error| format!("无法执行用量统计查询：{error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("无法读取用量统计结果：{error}"))?;
        drop(statement);
        Ok(rows)
    }

    fn usage_by_day(&self) -> Result<Vec<UsageDayRow>, String> {
        let connection = self.connection();
        let mut statement = connection
            .prepare(
                "SELECT substr(started_at, 1, 10) AS day,
                        COUNT(*),
                        COALESCE(SUM(CASE WHEN status = 'failed' THEN 1 ELSE 0 END), 0),
                        COALESCE(SUM(prompt_tokens), 0),
                        COALESCE(SUM(completion_tokens), 0)
                 FROM provider_calls WHERE status != 'started'
                 GROUP BY day ORDER BY day DESC LIMIT 14",
            )
            .map_err(|error| format!("无法准备按日用量统计查询：{error}"))?;
        let mut rows = statement
            .query_map([], |row| {
                Ok(UsageDayRow {
                    day: row.get(0)?,
                    calls: row.get(1)?,
                    failed_calls: row.get(2)?,
                    prompt_tokens: row.get(3)?,
                    completion_tokens: row.get(4)?,
                })
            })
            .map_err(|error| format!("无法执行按日用量统计查询：{error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("无法读取按日用量统计结果：{error}"))?;
        drop(statement);
        rows.reverse();
        Ok(rows)
    }

    fn usage_failure_categories(&self) -> Result<Vec<UsageFailureRow>, String> {
        let connection = self.connection();
        let mut statement = connection
            .prepare(
                "SELECT COALESCE(failure_category, 'unknown'), COUNT(*)
                 FROM provider_calls WHERE status = 'failed'
                 GROUP BY COALESCE(failure_category, 'unknown') ORDER BY COUNT(*) DESC",
            )
            .map_err(|error| format!("无法准备失败类别统计查询：{error}"))?;
        let rows = statement
            .query_map([], |row| {
                Ok(UsageFailureRow {
                    category: row.get(0)?,
                    calls: row.get(1)?,
                })
            })
            .map_err(|error| format!("无法执行失败类别统计查询：{error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("无法读取失败类别统计结果：{error}"))?;
        drop(statement);
        Ok(rows)
    }
}
