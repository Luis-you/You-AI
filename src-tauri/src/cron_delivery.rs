use serde::Serialize;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

const POLL_INTERVAL: Duration = Duration::from_secs(10);

/// 定时任务投递（自研内核版）：任务存于本地 storage.cron_jobs 表，桌面端自调度。
/// 到点先把任务标记为已推进（once 删除 / 周期重算 next_run_at）再投递：崩溃不会
/// 重复投递（at-most-once）；执行类任务带超时后台执行，不持锁、不阻塞后续投递。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CronReminderPayload {
    pub(crate) job_id: String,
    pub(crate) job_name: String,
    pub(crate) prompt: String,
    pub(crate) scheduled_at_ms: u64,
}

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

    let jobs = storage.list_cron_jobs().unwrap_or_default();
    let now = time::OffsetDateTime::now_utc();
    let now_ms = (now.unix_timestamp_nanos() / 1_000_000) as i64;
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
        if scheduled > now_ms || job.prompt.trim().is_empty() {
            continue;
        }
        // 先认领（推进/删除）再投递：emit 与 advance 不再是非原子对，
        // 进程崩溃最多丢失本轮提醒，不会重启后重复投递。
        if storage.advance_cron_job(&job.id, "completed").is_err() {
            // advance 失败（任务刚被删除/并发修改）：跳过本轮，不重试风暴。
            continue;
        }
        // 执行类任务：后台带超时执行，避免挂起任务阻塞后续所有投递。
        let mut delivery_text = job.prompt.clone();
        if job.task {
            if let Ok(engine) = build_cron_engine(app).await {
                let prompt = job.prompt.clone();
                match tokio::time::timeout(
                    std::time::Duration::from_secs(90),
                    engine.run_task(prompt),
                )
                .await
                {
                    Ok(Ok(result)) => delivery_text = result,
                    Ok(Err(error)) => delivery_text = format!("定时任务执行失败：{error}"),
                    Err(_) => delivery_text = "定时任务执行超时（超过 90 秒），已跳过本轮。".to_string(),
                }
            } else {
                delivery_text = "定时任务执行失败：无法初始化执行引擎。".to_string();
            }
        }
        let payload = CronReminderPayload {
            job_id: job.id.clone(),
            job_name: job.name.clone().unwrap_or_else(|| "定时提醒".to_string()),
            prompt: strip_speech_marker(&delivery_text),
            scheduled_at_ms: scheduled.max(0) as u64,
        };
        let _ = app.emit("cron-reminder", payload);
        crate::memory_bridge::diag_log(&format!(
            "[cron] delivered job {} task={} text={:?}",
            job.id,
            job.task,
            strip_speech_marker(&delivery_text).chars().take(60).collect::<String>()
        ));
    }
}

/// 构建用于定时任务执行的 Agent 引擎（只读工具，无审批交互）。
async fn build_cron_engine(app: &AppHandle) -> Result<crate::agent::AgentEngine, String> {
    let provider_state = app.state::<std::sync::Arc<crate::ProviderState>>();
    let storage_state = app.state::<crate::StorageState>();
    let agent_state = app.state::<std::sync::Arc<crate::agent::AgentState>>();
    let mcp_runtime = app.state::<std::sync::Arc<crate::mcp::McpRuntime>>();
    let storage = storage_state
        .0
        .as_ref()
        .map_err(Clone::clone)?
        .clone();
    let config = crate::agent_config(&provider_state, storage, None, None, None)?;
    Ok(crate::agent::AgentEngine::new(
        app.clone(),
        config,
        agent_state.inner().clone(),
        mcp_runtime.inner().clone(),
    ))
}

/// 执行类任务的 run_task 结果会带 `[YOU_AI_SPEECH]播报[/YOU_AI_SPEECH]` 开头标记
/// （模型按 SOUL 规则生成）。投递前剥离：有正文用正文，无正文用播报文案，
/// 并兜底清除所有标记字面量，避免气泡/卡片/TTS 念出标记。
fn strip_speech_marker(text: &str) -> String {
    let normalized = text.trim().replace("YOU_AI-SPEECH", "YOU_AI_SPEECH");
    let body_or_speech = if let Some(rest) = normalized.strip_prefix("[YOU_AI_SPEECH]") {
        if let Some(close) = rest.find("[/YOU_AI_SPEECH]") {
            let speech = rest[..close].trim();
            let body = rest[close + "[/YOU_AI_SPEECH]".len()..].trim();
            if body.is_empty() { speech.to_string() } else { body.to_string() }
        } else {
            rest.trim().to_string()
        }
    } else {
        normalized
    };
    body_or_speech
        .replace("[YOU_AI_SPEECH]", "")
        .replace("[/YOU_AI_SPEECH]", "")
        .trim()
        .to_string()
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

    #[test]
    fn strip_speech_marker_extracts_body_then_speech() {
        // 有正文：用正文
        assert_eq!(
            strip_speech_marker("[YOU_AI_SPEECH]播报文案[/YOU_AI_SPEECH]\n正文内容"),
            "正文内容"
        );
        // 无正文：用播报文案（报时任务常见形态）
        assert_eq!(
            strip_speech_marker("[YOU_AI_SPEECH]老师，现在是晚上九点。[/YOU_AI_SPEECH]\n\n"),
            "老师，现在是晚上九点。"
        );
        // 连字符变体
        assert_eq!(
            strip_speech_marker("[YOU_AI-SPEECH]播报[/YOU_AI-SPEECH]正文"),
            "正文"
        );
        // 未闭合：剥掉开头标记
        assert_eq!(strip_speech_marker("[YOU_AI_SPEECH]只有播报没闭合"), "只有播报没闭合");
        // 无标记：原样（trim）
        assert_eq!(strip_speech_marker("  普通文本  "), "普通文本");
        // 残留标记字面量兜底清除
        assert_eq!(strip_speech_marker("正文里有[/YOU_AI_SPEECH]残留"), "正文里有残留");
    }
}
