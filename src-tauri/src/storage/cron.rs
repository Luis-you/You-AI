use rusqlite::{params, OptionalExtension};

use super::Storage;

/// 定时任务行（桌面端自调度，替代 Hermes jobs API）。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CronJobRow {
    pub(crate) id: String,
    pub(crate) name: Option<String>,
    pub(crate) prompt: String,
    pub(crate) schedule_kind: String,
    pub(crate) schedule_value: String,
    pub(crate) enabled: bool,
    pub(crate) task: bool,
    pub(crate) next_run_at: Option<String>,
    pub(crate) last_run_at: Option<String>,
    pub(crate) last_status: Option<String>,
    pub(crate) created_at: String,
}

#[derive(Debug, Clone)]
pub(crate) struct NewCronJob<'a> {
    pub(crate) name: Option<&'a str>,
    pub(crate) prompt: &'a str,
    pub(crate) schedule_kind: &'a str,
    pub(crate) schedule_value: &'a str,
    pub(crate) task: bool,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NewCronJobInput {
    pub(crate) name: Option<String>,
    pub(crate) prompt: String,
    pub(crate) schedule_kind: String,
    pub(crate) schedule_value: String,
    /// true = 执行型任务（到点由 Agent 真正执行并汇报结果）；
    /// false / 缺省 = 提醒型（到点只弹气泡 + 播报）。
    #[serde(default)]
    pub(crate) task: bool,
}

/// 计算下一次执行时间（ISO8601 字符串）。
/// - once：schedule_value 为绝对时间（ISO8601），到点后任务结束；
/// - interval：schedule_value 为秒数（如 "1800"），now + value；
/// - daily：schedule_value 为 "HH:MM"，次日该时刻。
pub(crate) fn compute_next_run_at(kind: &str, value: &str, now: time::OffsetDateTime) -> Option<String> {
    let format = time::format_description::parse_borrowed::<2>(
        "[year]-[month]-[day]T[hour]:[minute]:[second]",
    )
    .ok()?;
    let next = match kind {
        "interval" => {
            let seconds = value.parse::<i64>().ok()?;
            // 最小间隔 60 秒，防止 0/负值导致到点即跑的无限循环。
            if seconds < 60 {
                return None;
            }
            now + time::Duration::seconds(seconds)
        }
        "daily" => {
            let mut parts = value.split(':');
            let hour: i64 = parts.next()?.parse().ok()?;
            let minute: i64 = parts.next()?.parse().ok()?;
            let mut next = now.replace_hour(hour as u8).ok()?.replace_minute(minute as u8).ok()?.replace_second(0).ok()?;
            if next <= now {
                next = next + time::Duration::days(1);
            }
            next
        }
        _ => return None,
    };
    next.format(&format).ok()
}

impl Storage {
    pub(crate) fn create_cron_job(&self, job: NewCronJob<'_>) -> Result<String, String> {
        // interval 下限统一在存储层强制（秒数可解析且 ≥60）：工具层/命令层都走这里，
        // 静默写 next_run_at=NULL 的任务永不触发且无反馈，属于不可接受分叉。
        if job.schedule_kind == "interval" {
            let seconds = job
                .schedule_value
                .parse::<i64>()
                .map_err(|_| "interval 的 schedule_value 必须是秒数。".to_string())?;
            if seconds < 60 {
                return Err("interval 间隔不能小于 60 秒。".to_string());
            }
        }
        let now = time::OffsetDateTime::now_utc();
        let next_run_at = match job.schedule_kind {
            "once" => Some(job.schedule_value.to_string()),
            _ => compute_next_run_at(job.schedule_kind, job.schedule_value, now),
        };
        let id = super::conversation::new_conversation_id();
        let connection = self.connection();
        connection
            .execute(
                "INSERT INTO cron_jobs
                    (id, name, prompt, schedule_kind, schedule_value, next_run_at, task)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, job.name, job.prompt, job.schedule_kind, job.schedule_value, next_run_at, job.task as i64],
            )
            .map_err(|error| format!("无法创建定时任务：{error}"))?;
        Ok(id)
    }

    pub(crate) fn list_cron_jobs(&self) -> Result<Vec<CronJobRow>, String> {
        let connection = self.connection();
        let mut statement = connection
            .prepare(
                "SELECT id, name, prompt, schedule_kind, schedule_value, enabled, task,
                        next_run_at, last_run_at, last_status, created_at
                 FROM cron_jobs ORDER BY created_at ASC",
            )
            .map_err(|error| format!("无法准备定时任务查询：{error}"))?;
        let rows = statement
            .query_map([], |row| {
                Ok(CronJobRow {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    prompt: row.get(2)?,
                    schedule_kind: row.get(3)?,
                    schedule_value: row.get(4)?,
                    enabled: row.get::<_, i64>(5)? != 0,
                    task: row.get::<_, i64>(6)? != 0,
                    next_run_at: row.get(7)?,
                    last_run_at: row.get(8)?,
                    last_status: row.get(9)?,
                    created_at: row.get(10)?,
                })
            })
            .map_err(|error| format!("无法执行定时任务查询：{error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("无法读取定时任务列表：{error}"))?;
        drop(statement);
        Ok(rows)
    }

    pub(crate) fn get_cron_job(&self, id: &str) -> Result<Option<CronJobRow>, String> {
        let connection = self.connection();
        connection
            .query_row(
                "SELECT id, name, prompt, schedule_kind, schedule_value, enabled, task,
                        next_run_at, last_run_at, last_status, created_at
                 FROM cron_jobs WHERE id = ?1",
                params![id],
                |row| {
                    Ok(CronJobRow {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        prompt: row.get(2)?,
                        schedule_kind: row.get(3)?,
                        schedule_value: row.get(4)?,
                        enabled: row.get::<_, i64>(5)? != 0,
                        task: row.get::<_, i64>(6)? != 0,
                        next_run_at: row.get(7)?,
                        last_run_at: row.get(8)?,
                        last_status: row.get(9)?,
                        created_at: row.get(10)?,
                    })
                },
            )
            .optional()
            .map_err(|error| format!("无法读取定时任务：{error}"))
    }

    pub(crate) fn set_cron_job_enabled(&self, id: &str, enabled: bool) -> Result<(), String> {
        let connection = self.connection();
        connection
            .execute(
                "UPDATE cron_jobs SET enabled = ?1 WHERE id = ?2",
                params![enabled as i64, id],
            )
            .map_err(|error| format!("无法更新定时任务状态：{error}"))?;
        Ok(())
    }

    /// 投递完成后推进调度：once 任务删除；interval/daily 重算 next_run_at。
    pub(crate) fn advance_cron_job(
        &self,
        id: &str,
        status: &str,
    ) -> Result<(), String> {
        let now = time::OffsetDateTime::now_utc();
        let job = self
            .get_cron_job(id)?
            .ok_or_else(|| "定时任务不存在。".to_string())?;
        let last_run_at = now
            .format(&time::format_description::parse_borrowed::<2>(
                "[year]-[month]-[day]T[hour]:[minute]:[second]",
            ).expect("static format"))
            .unwrap_or_default();
        let connection = self.connection();
        if job.schedule_kind == "once" {
            connection
                .execute("DELETE FROM cron_jobs WHERE id = ?1", params![id])
                .map_err(|error| format!("无法移除一次性定时任务：{error}"))?;
            return Ok(());
        }
        let next_run_at = compute_next_run_at(&job.schedule_kind, &job.schedule_value, now);
        connection
            .execute(
                "UPDATE cron_jobs
                 SET next_run_at = ?1, last_run_at = ?2, last_status = ?3
                 WHERE id = ?4",
                params![next_run_at, last_run_at, status, id],
            )
            .map_err(|error| format!("无法推进定时任务调度：{error}"))?;
        Ok(())
    }

    pub(crate) fn delete_cron_job(&self, id: &str) -> Result<(), String> {
        let connection = self.connection();
        connection
            .execute("DELETE FROM cron_jobs WHERE id = ?1", params![id])
            .map_err(|error| format!("无法删除定时任务：{error}"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn create_cron_job_rejects_interval_below_60_seconds() {
        let dir = std::env::temp_dir().join(format!(
            "you-ai-cron-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system time")
                .as_nanos()
        ));
        let storage = crate::storage::Storage::open_in_dir(&dir).expect("open storage");
        let rejected = storage.create_cron_job(super::NewCronJob {
            name: Some("过密"),
            prompt: "测试",
            schedule_kind: "interval",
            schedule_value: "30",
            task: false,
        });
        assert!(rejected.is_err());
        let accepted = storage
            .create_cron_job(super::NewCronJob {
                name: Some("正常"),
                prompt: "测试",
                schedule_kind: "interval",
                schedule_value: "60",
                task: false,
            })
            .expect("60s interval accepted");
        assert!(!accepted.is_empty());
        let invalid = storage.create_cron_job(super::NewCronJob {
            name: Some("非秒数"),
            prompt: "测试",
            schedule_kind: "interval",
            schedule_value: "abc",
            task: false,
        });
        assert!(invalid.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
