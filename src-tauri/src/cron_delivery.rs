use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use crate::hermes_runtime::HermesRuntime;

const POLL_INTERVAL: Duration = Duration::from_secs(10);
/// 任务从列表消失后，连续 N 轮轮询仍缺席才判定为「用户/agent 主动删除」。
/// 防止 Hermes 内部清空（wipe）与网络抖动导致缓存被误丢。
const GONE_CONFIRM_POLLS: u8 = 2;

/// 定时任务投递：Hermes 的 cron `deliver='local'` 只保存不投递，且 CN 运行时的
/// cron 执行路径不可靠（当前实例进程内调度器未启动；agent 工具创建的任务还会被
/// Hermes 内部静默全清）。桌面端自行轮询任务调度时间，到点直接把任务提示词作为
/// 提醒内容广播给各窗口（语音播报 + 桌宠卡片 + 聊天气泡）。
///
/// 防清空策略：缓存每个任务最后看到的调度信息。任务从列表消失时：
/// - 全部任务一起消失（疑似 Hermes 内部 wipe）：保留缓存，到点照常投递；
/// - 部分任务消失：连续两轮轮询确认后丢弃缓存（用户/agent 主动删除）。
///   用户在设置里删除任务时前端会额外调用 `forget_cron_delivery` 立即丢弃。
/// 一次性任务投递完成后由桌面端从 Hermes 删除（模拟「触发后自动结束」），
/// 删除失败会在后续轮询中重试。已投递记录落盘持久化，应用重启不会重复提醒。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CronReminderPayload {
    pub(crate) job_id: String,
    pub(crate) job_name: String,
    pub(crate) prompt: String,
    pub(crate) scheduled_at_ms: u64,
}

#[derive(Debug, Clone)]
struct PendingJob {
    name: String,
    prompt: String,
    scheduled_ms: i64,
    enabled: bool,
    paused: bool,
    /// 一次性任务（schedule.kind == "once"）：投递完成后从 Hermes 列表删除。
    once: bool,
}

#[derive(Debug, Default)]
struct CronDeliveryData {
    /// job_id -> 已投递的调度时间戳（毫秒）。同一调度时间只投递一次；
    /// 以时间戳为键，避免 next_run_at 字符串格式变化导致重复投递。
    delivered: HashMap<String, i64>,
    /// job_id -> 最后看到的调度信息；任务被 Hermes 清掉后仍保留（防 wipe）。
    pending: HashMap<String, PendingJob>,
    /// job_id -> 连续缺席轮数（部分消失场景的删除确认计数）。
    gone_candidates: HashMap<String, u8>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PersistedDelivered {
    delivered: HashMap<String, i64>,
}

#[derive(Debug)]
struct DeliveryPlan {
    emits: Vec<CronReminderPayload>,
    /// 已投递且仍留在列表中的一次性任务 id：本轮从 Hermes 删除；删除失败下轮重试。
    cleanup_once_ids: Vec<String>,
}

#[derive(Default)]
pub(crate) struct CronDeliveryState(Mutex<CronDeliveryData>);

impl CronDeliveryState {
    fn forget(&self, job_id: &str) {
        let mut data = self.0.lock().expect("cron delivery lock");
        data.pending.remove(job_id);
        data.delivered.remove(job_id);
        data.gone_candidates.remove(job_id);
    }
}

/// 解析 Hermes 返回的 ISO8601 调度时间
/// （`2026-08-04T16:45:50.633739+08:00` 或 `...Z`）为毫秒时间戳。
fn parse_schedule_ms(value: &str) -> Option<i64> {
    if let Ok(dt) = OffsetDateTime::parse(value, &Rfc3339) {
        return Some((dt.unix_timestamp_nanos() / 1_000_000) as i64);
    }
    let candidate = value
        .strip_suffix('Z')
        .map(|head| format!("{head}+00:00"))
        .unwrap_or_else(|| value.to_string());
    let format = time::format_description::parse_borrowed::<2>(
        "[year]-[month]-[day]T[hour]:[minute]:[second][optional [.[subsecond digits:1+]]][offset_hour][optional :[offset_minute]]",
    )
    .ok()?;
    OffsetDateTime::parse(&candidate, &format)
        .ok()
        .map(|dt| (dt.unix_timestamp_nanos() / 1_000_000) as i64)
}

/// 纯判定逻辑：合并列表与缓存，产出本轮应投递的提醒与清理动作，并维护投递状态。
fn plan_deliveries(
    jobs: &serde_json::Value,
    now_ms: i64,
    data: &mut CronDeliveryData,
) -> DeliveryPlan {
    let mut parsed: Vec<(String, PendingJob)> = Vec::new();
    if let Some(array) = jobs.as_array() {
        for job in array {
            let Some(job) = job.as_object() else { continue };
            let enabled = job.get("enabled").and_then(|value| value.as_bool()) != Some(false);
            let paused = job.get("state").and_then(|value| value.as_str()) == Some("paused");
            let once = job
                .get("schedule")
                .and_then(|value| value.get("kind"))
                .and_then(|value| value.as_str())
                == Some("once")
                || job
                    .get("repeat")
                    .and_then(|value| value.get("times"))
                    .and_then(|value| value.as_i64())
                    == Some(1);
            let Some(job_id) = job
                .get("id")
                .or_else(|| job.get("job_id"))
                .and_then(|value| value.as_str())
            else {
                continue;
            };
            let Some(next_run_at) = job
                .get("next_run_at")
                .or_else(|| job.get("next_run"))
                .and_then(|value| value.as_str())
            else {
                continue;
            };
            let Some(scheduled_ms) = parse_schedule_ms(next_run_at) else {
                continue;
            };
            let prompt = job
                .get("prompt")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .to_string();
            let name = job
                .get("name")
                .and_then(|value| value.as_str())
                .unwrap_or("定时任务")
                .to_string();
            parsed.push((
                job_id.to_string(),
                PendingJob {
                    name,
                    prompt,
                    scheduled_ms,
                    enabled,
                    paused,
                    once,
                },
            ));
        }
    }

    let current: HashSet<String> = parsed.iter().map(|(id, _)| id.clone()).collect();
    let known: HashSet<String> = data.pending.keys().cloned().collect();
    let disappeared: Vec<String> = known.difference(&current).cloned().collect();
    let total_disappearance = !known.is_empty() && disappeared.len() == known.len();
    if !disappeared.is_empty() {
        for job_id in &disappeared {
            *data.gone_candidates.entry(job_id.clone()).or_insert(0) += 1;
        }
        if !total_disappearance {
            // 部分消失：连续两轮确认是「用户/agent 主动删除」后才丢弃缓存。
            // 全部消失视为 Hermes 内部清空（wipe），保留缓存到点照常投递。
            let confirmed: Vec<String> = disappeared
                .iter()
                .filter(|job_id| data.gone_candidates.get(*job_id).copied().unwrap_or(0) >= GONE_CONFIRM_POLLS)
                .cloned()
                .collect();
            for job_id in confirmed {
                data.pending.remove(&job_id);
                data.delivered.remove(&job_id);
                data.gone_candidates.remove(&job_id);
            }
        }
    }
    for job_id in &current {
        data.gone_candidates.remove(job_id);
    }

    for (job_id, job) in parsed {
        if data
            .pending
            .get(&job_id)
            .is_some_and(|known_job| known_job.scheduled_ms != job.scheduled_ms)
        {
            // 调度时间变化（新一轮调度）：清除已投递标记，允许再次投递。
            data.delivered.remove(&job_id);
        }
        data.pending.insert(job_id, job);
    }
    // 已投递记录只对仍缓存的 job 有意义；顺带清理落盘文件中的陈旧条目。
    data.delivered.retain(|job_id, _| data.pending.contains_key(job_id));

    let mut emits = Vec::new();
    for (job_id, job) in &data.pending {
        if !job.enabled || job.paused {
            continue;
        }
        if now_ms < job.scheduled_ms {
            continue;
        }
        if job.prompt.trim().is_empty() {
            continue;
        }
        if data.delivered.get(job_id) == Some(&job.scheduled_ms) {
            continue;
        }
        data.delivered.insert(job_id.clone(), job.scheduled_ms);
        emits.push(CronReminderPayload {
            job_id: job_id.clone(),
            job_name: job.name.clone(),
            prompt: job.prompt.clone(),
            scheduled_at_ms: job.scheduled_ms.max(0) as u64,
        });
    }

    // 已投递的一次性任务若仍留在列表中：每轮重试删除，直到从 Hermes 移除。
    let cleanup_once_ids: Vec<String> = data
        .pending
        .iter()
        .filter(|(job_id, job)| {
            job.once && current.contains(*job_id) && data.delivered.get(*job_id) == Some(&job.scheduled_ms)
        })
        .map(|(job_id, _)| job_id.clone())
        .collect();

    // 已投递且已不在列表中（一次性任务已结束并被移除）：清理。
    let finished: Vec<String> = data
        .pending
        .keys()
        .filter(|job_id| data.delivered.contains_key(*job_id) && !current.contains(*job_id))
        .cloned()
        .collect();
    for job_id in finished {
        data.pending.remove(&job_id);
        data.delivered.remove(&job_id);
        data.gone_candidates.remove(&job_id);
    }

    DeliveryPlan {
        emits,
        cleanup_once_ids,
    }
}

fn state_path(app: &AppHandle) -> Option<PathBuf> {
    let dir = app.path().app_data_dir().ok()?;
    Some(dir.join("cron_delivery_state.json"))
}

fn persist_delivered(app: &AppHandle, data: &CronDeliveryData) {
    let Some(path) = state_path(app) else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(&PersistedDelivered {
        delivered: data.delivered.clone(),
    }) {
        let _ = std::fs::write(path, json);
    }
}

fn load_delivered(app: &AppHandle, data: &mut CronDeliveryData) {
    let Some(path) = state_path(app) else { return };
    if let Ok(raw) = std::fs::read_to_string(path) {
        if let Ok(loaded) = serde_json::from_str::<PersistedDelivered>(&raw) {
            data.delivered = loaded.delivered;
        }
    }
}

pub(crate) fn spawn_cron_delivery(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        {
            let state = app.state::<CronDeliveryState>();
            let mut data = state.0.lock().expect("cron delivery lock");
            load_delivered(&app, &mut data);
        }
        loop {
            poll_cron_deliveries(&app).await;
            tokio::time::sleep(POLL_INTERVAL).await;
        }
    });
}

async fn poll_cron_deliveries(app: &AppHandle) {
    let runtime = app.state::<HermesRuntime>();
    if runtime.status().phase != "ready" {
        return;
    }
    // 没有任何窗口时没有监听者：本轮跳过投递（不标记已投递），等窗口出现后重试。
    if app.webview_windows().is_empty() {
        return;
    }

    let jobs = {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let runtime = app.state::<HermesRuntime>();
            runtime.dashboard_request("/api/cron/jobs?profile=default", "GET", None)
        })
        .await
        .ok()
        .and_then(|result| result.ok())
    };
    let Some(jobs) = jobs else {
        return;
    };

    let state = app.state::<CronDeliveryState>();
    let now_ms = crate::unix_time_ms() as i64;
    let (emits, cleanup_once_ids) = {
        let mut data = state.0.lock().expect("cron delivery lock");
        let plan = plan_deliveries(&jobs, now_ms, &mut data);
        persist_delivered(app, &data);
        (plan.emits, plan.cleanup_once_ids)
    };
    for payload in emits {
        let _ = app.emit("cron-reminder", payload);
    }
    for job_id in cleanup_once_ids {
        let app = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            let runtime = app.state::<HermesRuntime>();
            runtime.dashboard_request(
                &format!("/api/cron/jobs/{job_id}?profile=default"),
                "DELETE",
                None,
            )
        })
        .await;
    }
}

/// 前端删除任务时同步调用：立即丢弃该任务的投递缓存，避免「删了还提醒」。
#[tauri::command]
pub(crate) fn forget_cron_delivery(app: AppHandle, state: State<'_, CronDeliveryState>, job_id: String) {
    state.forget(&job_id);
    {
        let data = state.0.lock().expect("cron delivery lock");
        persist_delivered(&app, &data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn job(id: &str, next_run_at: &str, name: &str, prompt: &str) -> serde_json::Value {
        json!({
            "id": id,
            "name": name,
            "prompt": prompt,
            "enabled": true,
            "state": "scheduled",
            "next_run_at": next_run_at
        })
    }

    fn once_job(id: &str, next_run_at: &str, name: &str, prompt: &str) -> serde_json::Value {
        let mut job = job(id, next_run_at, name, prompt);
        job["schedule"] = json!({"kind": "once", "run_at": next_run_at, "display": "once in 1m"});
        job["repeat"] = json!({"times": 1, "completed": 0});
        job
    }

    #[test]
    fn parse_schedule_ms_handles_offset_zulu_and_no_subsecond() {
        let offset = parse_schedule_ms("2026-08-04T16:45:50.633739+08:00").expect("offset");
        assert_eq!(offset, 1_785_833_150_633);
        let zulu = parse_schedule_ms("2026-08-04T08:45:50.633739Z").expect("zulu");
        assert_eq!(zulu, 1_785_833_150_633);
        let plain = parse_schedule_ms("2026-08-04T16:45:50+08:00").expect("plain");
        assert_eq!(plain, 1_785_833_150_000);
        assert!(parse_schedule_ms("not-a-time").is_none());
    }

    #[test]
    fn due_jobs_are_delivered_once_and_paused_disabled_are_skipped() {
        let now = 1_785_833_150_000 + 100;
        let mut paused = job("paused", "2026-08-04T16:00:00+08:00", "暂停", "跳过");
        paused["state"] = json!("paused");
        let mut disabled = job("disabled", "2026-08-04T16:00:00+08:00", "停用", "跳过");
        disabled["enabled"] = json!(false);
        let jobs = json!([
            job("due", "2026-08-04T16:45:50+08:00", "喝水提醒", "老师，该喝水了"),
            paused,
            disabled,
            job("future", "2026-08-05T16:45:50+08:00", "未来", "跳过")
        ]);

        let mut data = CronDeliveryData::default();
        let plan = plan_deliveries(&jobs, now, &mut data);
        assert_eq!(plan.emits.len(), 1);
        assert_eq!(plan.emits[0].job_id, "due");
        assert_eq!(plan.emits[0].prompt, "老师，该喝水了");

        // 同一调度时间不重复投递
        let plan = plan_deliveries(&jobs, now + 10_000, &mut data);
        assert!(plan.emits.is_empty());
    }

    #[test]
    fn wiped_jobs_stay_cached_and_deliver_at_schedule() {
        let now = 1_785_833_150_000 + 100;
        let jobs = json!([job("water", "2026-08-04T16:45:50+08:00", "喝水提醒", "老师，该喝水了")]);

        let mut data = CronDeliveryData::default();
        // 第一次轮询：任务在列表里但还没到点 → 缓存
        let plan = plan_deliveries(&jobs, now - 5_000, &mut data);
        assert!(plan.emits.is_empty());
        assert!(data.pending.contains_key("water"));

        // 第二次轮询：Hermes 把全部任务清掉（wipe），任务已不在列表
        let wiped = json!([]);
        // 未到点：不投递，缓存保留
        let plan = plan_deliveries(&wiped, now - 1_000, &mut data);
        assert!(plan.emits.is_empty());
        assert!(data.pending.contains_key("water"));

        // 到点：即使不在列表也照常投递
        let plan = plan_deliveries(&wiped, now + 1_000, &mut data);
        assert_eq!(plan.emits.len(), 1);
        assert_eq!(plan.emits[0].job_id, "water");

        // 已投递且不在列表 → 清理
        let plan = plan_deliveries(&wiped, now + 60_000, &mut data);
        assert!(plan.emits.is_empty());
        assert!(data.pending.is_empty());
    }

    #[test]
    fn partial_removal_requires_two_consecutive_polls() {
        let now = 1_785_833_150_000 + 100;
        let jobs = json!([
            job("a", "2026-08-04T16:45:50+08:00", "任务A", "提醒A"),
            job("b", "2026-08-04T16:45:50+08:00", "任务B", "提醒B")
        ]);

        let mut data = CronDeliveryData::default();
        let _ = plan_deliveries(&jobs, now - 5_000, &mut data);
        assert_eq!(data.pending.len(), 2);

        let one_left = json!([job("b", "2026-08-04T16:45:50+08:00", "任务B", "提醒B")]);

        // 第一轮缺席：还不能判定为删除，a 的缓存保留
        let plan = plan_deliveries(&one_left, now - 4_000, &mut data);
        assert!(plan.emits.is_empty());
        assert!(data.pending.contains_key("a"));
        assert!(data.pending.contains_key("b"));

        // 连续第二轮缺席：判定为主动删除，丢弃 a 的缓存
        let plan = plan_deliveries(&one_left, now + 1_000, &mut data);
        assert_eq!(plan.emits.len(), 1);
        assert_eq!(plan.emits[0].job_id, "b");
        assert!(!data.pending.contains_key("a"));
        assert!(data.pending.contains_key("b"));
    }

    #[test]
    fn forget_drops_pending_delivered_and_gone_tracking() {
        let now = 1_785_833_150_000 + 100;
        let jobs = json!([job("a", "2026-08-04T16:45:50+08:00", "任务A", "提醒A")]);
        let mut data = CronDeliveryData::default();
        let _ = plan_deliveries(&jobs, now - 5_000, &mut data);
        assert!(data.pending.contains_key("a"));

        let state = CronDeliveryState(Mutex::new(data));
        state.forget("a");
        let data = state.0.lock().expect("lock");
        assert!(data.pending.is_empty());
        assert!(data.delivered.is_empty());
        assert!(data.gone_candidates.is_empty());
    }

    #[test]
    fn delivered_once_jobs_are_retried_until_removed() {
        let now = 1_785_833_150_000 + 100;
        let jobs = json!([once_job("once", "2026-08-04T16:45:50+08:00", "喝水提醒", "老师，该喝水了")]);

        let mut data = CronDeliveryData::default();
        // 到点投递 → 一次性任务进入清理清单
        let plan = plan_deliveries(&jobs, now, &mut data);
        assert_eq!(plan.emits.len(), 1);
        assert_eq!(plan.cleanup_once_ids, vec!["once".to_string()]);

        // DELETE 失败/未生效：任务仍在列表 → 下一轮继续重试删除（不再投递）
        let plan = plan_deliveries(&jobs, now + 10_000, &mut data);
        assert!(plan.emits.is_empty());
        assert_eq!(plan.cleanup_once_ids, vec!["once".to_string()]);

        // DELETE 生效：任务离开列表 → 清理完成
        let plan = plan_deliveries(&json!([]), now + 20_000, &mut data);
        assert!(plan.emits.is_empty());
        assert!(plan.cleanup_once_ids.is_empty());
        assert!(data.pending.is_empty());
    }

    #[test]
    fn recurring_jobs_are_not_cleaned_and_schedule_change_reallows_delivery() {
        let now = 1_785_833_150_000 + 100;
        let mut recurring = once_job("recur", "2026-08-04T16:45:50+08:00", "周期", "提醒");
        recurring["schedule"] = json!({"kind": "interval", "display": "every 30m"});
        recurring["repeat"] = json!({"times": null, "completed": 0});
        let jobs = json!([recurring]);

        let mut data = CronDeliveryData::default();
        let plan = plan_deliveries(&jobs, now, &mut data);
        assert_eq!(plan.emits.len(), 1);
        assert!(plan.cleanup_once_ids.is_empty());

        // 调度时间变化（下一轮）→ 允许再次投递
        let mut next = once_job("recur", "2026-08-04T17:15:50+08:00", "周期", "提醒");
        next["schedule"] = json!({"kind": "interval", "display": "every 30m"});
        next["repeat"] = json!({"times": null, "completed": 0});
        let plan = plan_deliveries(&json!([next]), now + 1_800_000, &mut data);
        assert_eq!(plan.emits.len(), 1);
        assert_eq!(plan.emits[0].job_id, "recur");
    }
}
