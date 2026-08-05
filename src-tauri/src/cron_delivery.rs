use serde::Serialize;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Mutex;

use crate::storage::Storage;

const POLL_INTERVAL: Duration = Duration::from_secs(10);

/// 定时任务投递（自研内核版）：任务存于本地 storage.cron_jobs 表，桌面端自调度。
/// 到点直接把任务提示词作为提醒内容广播给各窗口（语音播报 + 桌宠卡片 + 聊天气泡），
/// 投递后推进调度：一次性任务删除，周期/每日任务重算 next_run_at。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CronReminderPayload {
    pub(crate) job_id: String,
    pub(crate) job_name: String,
    pub(crate) prompt: String,
    pub(crate) scheduled_at_ms: u64,
}

#[derive(Default)]
pub(crate) struct CronDeliveryState(Mutex<()>);

pub(crate) fn spawn_cron_delivery(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            poll_cron_deliveries(&app).await;
            tokio::time::sleep(POLL_INTERVAL).await;
        }
    });
}

async fn poll_cron_deliveries(app: &AppHandle) {
    // 没有任何窗口时没有监听者：跳过本轮（等窗口出现后重试）。
    if app.webview_windows().is_empty() {
        return;
    }
    let storage = {
        let state = app.state::<crate::StorageState>();
        match state.0.as_ref() {
            Ok(storage) => storage.clone(),
            Err(_) => return,
        }
    };

    let state = app.state::<CronDeliveryState>();
    let _guard = state.0.lock().await;

    let jobs = storage.list_cron_jobs().unwrap_or_default();
    let now = time::OffsetDateTime::now_utc();
    for job in jobs {
        if !job.enabled {
            continue;
        }
        let Some(next_run_at) = job.next_run_at.as_deref() else {
            continue;
        };
        let Some(scheduled) = parse_iso_ms(next_run_at) else {
            continue;
        };
        if scheduled > (now.unix_timestamp_nanos() / 1_000_000) as i64 {
            continue;
        }
        if job.prompt.trim().is_empty() {
            continue;
        }
        let payload = CronReminderPayload {
            job_id: job.id.clone(),
            job_name: job.name.clone().unwrap_or_else(|| "定时提醒".to_string()),
            prompt: job.prompt.clone(),
            scheduled_at_ms: scheduled.max(0) as u64,
        };
        let _ = app.emit("cron-reminder", payload);
        let _ = storage.advance_cron_job(&job.id, "completed");
    }
}

/// 解析 ISO8601（含 UTC Z / 带 offset / 无 offset 视为 UTC / 秒精度 / 无小数秒）为毫秒时间戳。
fn parse_iso_ms(value: &str) -> Option<i64> {
    let candidate = value
        .strip_suffix('Z')
        .map(|head| format!("{head}+00:00"))
        .unwrap_or_else(|| value.to_string());
    let formats = [
        "[year]-[month]-[day]T[hour]:[minute]:[second][.[subsecond digits:1+]][offset_hour]:[offset_minute]",
        "[year]-[month]-[day]T[hour]:[minute]:[second][offset_hour]:[offset_minute]",
    ];
    for format in formats {
        let Ok(description) = time::format_description::parse_borrowed::<2>(format) else {
            continue;
        };
        if let Ok(parsed) = time::OffsetDateTime::parse(&candidate, &description) {
            return Some((parsed.unix_timestamp_nanos() / 1_000_000) as i64);
        }
    }
    // 无 offset（compute_next_run_at 产出的 UTC 字符串）：按 UTC 解释。
    let Ok(description) = time::format_description::parse_borrowed::<2>(
        "[year]-[month]-[day]T[hour]:[minute]:[second]",
    ) else {
        return None;
    };
    time::PrimitiveDateTime::parse(&candidate, &description)
        .ok()
        .map(|parsed| (parsed.assume_utc().unix_timestamp_nanos() / 1_000_000) as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_iso_ms_handles_z_and_offset() {
        let zulu = parse_iso_ms("2026-08-04T08:45:50Z").expect("zulu");
        assert_eq!(zulu, 1_785_833_150_000);
        let offset = parse_iso_ms("2026-08-04T16:45:50+08:00").expect("offset");
        assert_eq!(offset, 1_785_833_150_000);
        // compute_next_run_at 产出的无 offset UTC 字符串
        let naive = parse_iso_ms("2026-08-04T08:45:50").expect("naive utc");
        assert_eq!(naive, 1_785_833_150_000);
        assert!(parse_iso_ms("not-a-time").is_none());
    }
}
