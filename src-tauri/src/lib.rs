pub mod embeddings;
mod agent;
mod agent_tools;
mod bridge;
mod codex;
mod cron_delivery;
mod local_model;
mod mcp;
mod skills;
mod local_model_protocol;
mod local_tts_runtime;
mod memory_bridge;
mod minecraft;
mod perception;
mod proactive;
mod provider;
mod settings;
pub mod storage;

use provider::chat::{
    CallRecorder, ChatRequest, ChatStreamEvent, OpenAiChatAdapter, StreamCancellation,
};
use provider::tts::{LocalCosyVoiceAdapter, MimoTtsAdapter, TtsRequest};
use provider::vision::{OpenAiVisionAdapter, VisionRequest};
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::{
    collections::VecDeque,
    fs,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Emitter, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};
use tauri_plugin_global_shortcut::{Code, Modifiers, ShortcutState};
use tauri_plugin_window_state::StateFlags;
use windows::Win32::{
    System::{
        Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        },
        SystemInformation::GetLocalTime,
    },
    UI::Shell::{FileOpenDialog, IFileOpenDialog, FOS_PICKFOLDERS, SIGDN_FILESYSPATH},
};

const CLICK_THROUGH_SHORTCUT: &str = "ctrl+shift+y";
pub(crate) const MIMO_DEFAULT_BASE_URL: &str = "https://api.xiaomimimo.com/v1";
const MIMO_CREDENTIAL_TARGET: &str = "you-ai.mimo.api-key";
const MIMO_CREDENTIAL_SERVICE: &str = "You AI";
const MIMO_CREDENTIAL_ACCOUNT: &str = "MiMo API Key";
const MIMO_API_KEY_ENV: &str = "YOU_AI_MIMO_API_KEY";
/// Tavily 搜索 Key 存 Windows 凭据管理器（与 Provider Key 同策略），不落 settings.json。
const TAVILY_CREDENTIAL_TARGET: &str = "you-ai.tavily.api-key";
const TAVILY_CREDENTIAL_ACCOUNT: &str = "Tavily API Key";
const ASSIST_CAPTURE_INTERVAL: Duration = Duration::from_secs(30);
const ASSIST_PROVIDER_MIN_INTERVAL_MS: u64 = 60_000;
const ASSIST_PROVIDER_WINDOW_MS: u64 = 60 * 60 * 1_000;
const ASSIST_PROVIDER_MAX_CALLS_PER_HOUR: usize = 10;
const ASSIST_FINGERPRINT_CHANGE_THRESHOLD: u32 = 8;
// 推理模型 reasoning 消耗不确定，小输出场景也要给足 max_tokens 空间。
const INSIGHT_JUDGE_MAX_TOKENS: u32 = 512;

pub(crate) fn unix_time_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u128::from(u64::MAX)) as u64
}

fn local_hour() -> u8 {
    let time = unsafe { GetLocalTime() };
    time.wHour.min(23) as u8
}

#[derive(Default)]
struct ClickThroughState(AtomicBool);

#[derive(Default)]
struct PerceptionRuntimeState(Mutex<PerceptionRuntimeData>);

#[derive(Default)]
struct PerceptionRuntimeData {
    session_id: u64,
    phase: PerceptionRuntimePhase,
    source: Option<PerceptionSessionSource>,
    snapshot: Option<perception::ObservationSnapshot>,
    understanding: Option<VisionUnderstandingView>,
    vision_error: Option<String>,
    cancellation: Option<StreamCancellation>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum PerceptionRuntimePhase {
    #[default]
    Idle,
    LocalObservation,
    VisualUnderstanding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PerceptionSessionSource {
    Manual,
    Assist,
}

#[derive(Default)]
struct PerceptionAssistState(Mutex<PerceptionAssistData>);

#[derive(Default)]
struct ProactiveRuntimeState(Mutex<proactive::ProactiveRuntime>);

/// P8-003：当前情绪表情状态（前端解析模型表情标记后上报的白名单枚举值）。
#[derive(Default)]
struct ExpressionState(Mutex<Option<String>>);

#[derive(Default)]
struct ObservationInsightGateState(Mutex<proactive::ObservationInsightGate>);

#[derive(Default)]
struct PerceptionAssistData {
    generation: u64,
    in_progress: bool,
    baseline: Option<perception::ObservationSignature>,
    pending_change: bool,
    provider_call_times_ms: VecDeque<u64>,
    last_provider_call_ms: Option<u64>,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct HermesConversationSnapshot {
    conversation_id: Option<String>,
    is_streaming: bool,
}

#[derive(Default)]
struct HermesConversationSelection(Mutex<HermesConversationSnapshot>);

/// 存储初始化结果：失败时应用继续运行，聊天等依赖存储的能力保持关闭并报告原因。
struct StorageState(Result<Arc<storage::Storage>, String>);

#[derive(Default)]
struct TtsSynthesisState(Mutex<Option<ActiveTtsSynthesis>>);

struct ActiveTtsSynthesis {
    request_id: String,
    cancellation: StreamCancellation,
}

impl TtsSynthesisState {
    /// 占用单飞槽位并返回 RAII 守卫。守卫 drop 时自动释放槽位：
    /// 手写 `finish()` 的早退路径极易遗漏（D-001 的根因是四条 `?` 早退没有释放，
    /// 导致此后所有 TTS 恒报「正在准备语音」，只能重启进程恢复）。
    fn begin(&self, request_id: &str) -> Result<(TtsSynthesisGuard<'_>, StreamCancellation), String> {
        let mut active = self.0.lock().expect("TTS synthesis lock");
        if active.is_some() {
            return Err("阿洛娜正在准备语音，请先停止当前播报。".to_string());
        }

        let cancellation = StreamCancellation::default();
        *active = Some(ActiveTtsSynthesis {
            request_id: request_id.to_string(),
            cancellation: cancellation.clone(),
        });
        drop(active);
        Ok((
            TtsSynthesisGuard {
                state: self,
                request_id: request_id.to_string(),
            },
            cancellation,
        ))
    }

    fn cancel(&self, request_id: &str) -> bool {
        let active = self.0.lock().expect("TTS synthesis lock");
        let Some(active) = active
            .as_ref()
            .filter(|active| active.request_id == request_id)
        else {
            return false;
        };
        active.cancellation.cancel();
        true
    }

    fn finish(&self, request_id: &str) {
        let mut active = self.0.lock().expect("TTS synthesis lock");
        if active
            .as_ref()
            .is_some_and(|active| active.request_id == request_id)
        {
            *active = None;
        }
    }

    #[cfg(test)]
    fn is_busy(&self) -> bool {
        self.0.lock().expect("TTS synthesis lock").is_some()
    }
}

/// TTS 单飞槽位守卫：无论正常返回、`?` 早退还是 panic 展开，都会释放槽位。
struct TtsSynthesisGuard<'a> {
    state: &'a TtsSynthesisState,
    request_id: String,
}

impl Drop for TtsSynthesisGuard<'_> {
    fn drop(&mut self) {
        self.state.finish(&self.request_id);
    }
}

struct ProviderState {
    /// 设置文件所在目录；无法定位时拒绝保存并保留启动警告。
    data_dir: Option<PathBuf>,
    /// 启动时读取设置文件产生的警告（文件损坏等），供设置窗口显示。
    load_warning: Mutex<Option<String>>,
    settings: Mutex<settings::PersistedSettings>,
}

impl ProviderState {
    fn initialize() -> Self {
        let state = match storage::default_data_dir() {
            Ok(data_dir) => {
                let (persisted, load_warning) = settings::load(&data_dir);
                Self {
                    data_dir: Some(data_dir),
                    load_warning: Mutex::new(load_warning),
                    settings: Mutex::new(persisted),
                }
            }
            Err(error) => Self {
                data_dir: None,
                load_warning: Mutex::new(Some(format!(
                    "无法定位数据目录，设置无法持久化：{error}"
                ))),
                settings: Mutex::new(settings::PersistedSettings::default()),
            },
        };
        migrate_tavily_key_to_credential(&state);
        state
    }

    fn persist_settings(&self, updated: settings::PersistedSettings) -> Result<(), String> {
        let data_dir = self.data_dir.as_ref().ok_or_else(|| {
            self.load_warning
                .lock()
                .expect("provider warning lock")
                .clone()
                .unwrap_or_else(|| "无法定位设置数据目录。".to_string())
        })?;
        settings::save(data_dir, &updated)?;

        *self.settings.lock().expect("provider settings lock") = updated;
        *self.load_warning.lock().expect("provider warning lock") = None;
        Ok(())
    }
}

impl ClickThroughState {
    fn is_enabled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    fn set_enabled(&self, enabled: bool) {
        self.0.store(enabled, Ordering::Relaxed);
    }
}

impl PerceptionAssistState {
    fn reset(&self) {
        let mut assist = self.0.lock().expect("perception assist lock");
        assist.generation = assist.generation.wrapping_add(1);
        assist.in_progress = false;
        assist.baseline = None;
        assist.pending_change = false;
    }

    fn begin_sample(&self) -> Option<u64> {
        let mut assist = self.0.lock().expect("perception assist lock");
        if assist.in_progress {
            return None;
        }
        assist.in_progress = true;
        Some(assist.generation)
    }

    fn is_active(&self, generation: u64) -> bool {
        let assist = self.0.lock().expect("perception assist lock");
        assist.in_progress && assist.generation == generation
    }

    fn record_sample(
        &self,
        generation: u64,
        signature: perception::ObservationSignature,
    ) -> Option<bool> {
        let mut assist = self.0.lock().expect("perception assist lock");
        if !assist.in_progress || assist.generation != generation {
            return None;
        }
        let changed = assist.baseline.is_some_and(|baseline| {
            baseline.window_id != signature.window_id
                || baseline.fingerprint.hamming_distance(signature.fingerprint)
                    >= ASSIST_FINGERPRINT_CHANGE_THRESHOLD
        });
        assist.baseline = Some(signature);
        assist.pending_change |= changed;
        Some(assist.pending_change)
    }

    fn reserve_provider_call(&self, generation: u64, now_ms: u64) -> bool {
        let mut assist = self.0.lock().expect("perception assist lock");
        if !assist.in_progress || assist.generation != generation || !assist.pending_change {
            return false;
        }
        while assist
            .provider_call_times_ms
            .front()
            .is_some_and(|time| now_ms.saturating_sub(*time) >= ASSIST_PROVIDER_WINDOW_MS)
        {
            assist.provider_call_times_ms.pop_front();
        }
        let interval_elapsed = assist
            .last_provider_call_ms
            .is_none_or(|last| now_ms.saturating_sub(last) >= ASSIST_PROVIDER_MIN_INTERVAL_MS);
        if !interval_elapsed
            || assist.provider_call_times_ms.len() >= ASSIST_PROVIDER_MAX_CALLS_PER_HOUR
        {
            return false;
        }

        assist.pending_change = false;
        assist.last_provider_call_ms = Some(now_ms);
        assist.provider_call_times_ms.push_back(now_ms);
        true
    }

    fn finish_sample(&self, generation: u64) {
        let mut assist = self.0.lock().expect("perception assist lock");
        if assist.generation == generation {
            assist.in_progress = false;
        }
    }
}

impl PerceptionRuntimeState {
    fn begin(&self, source: PerceptionSessionSource) -> Result<u64, String> {
        let mut runtime = self.0.lock().expect("perception runtime lock");
        if runtime.phase != PerceptionRuntimePhase::Idle {
            return Err("本地观察会话已经开始。".to_string());
        }
        runtime.session_id = runtime.session_id.wrapping_add(1).max(1);
        runtime.phase = PerceptionRuntimePhase::LocalObservation;
        runtime.source = Some(source);
        runtime.snapshot = None;
        runtime.understanding = None;
        runtime.vision_error = None;
        runtime.cancellation = None;
        Ok(runtime.session_id)
    }

    fn set_snapshot(&self, session_id: u64, snapshot: perception::ObservationSnapshot) -> bool {
        let mut runtime = self.0.lock().expect("perception runtime lock");
        if runtime.session_id != session_id
            || runtime.phase != PerceptionRuntimePhase::LocalObservation
        {
            return false;
        }
        runtime.snapshot = Some(snapshot);
        true
    }

    fn begin_visual(&self, session_id: u64, cancellation: StreamCancellation) -> bool {
        let mut runtime = self.0.lock().expect("perception runtime lock");
        if runtime.session_id != session_id
            || runtime.phase != PerceptionRuntimePhase::LocalObservation
        {
            return false;
        }
        runtime.phase = PerceptionRuntimePhase::VisualUnderstanding;
        runtime.cancellation = Some(cancellation);
        true
    }

    fn finish_visual(&self, session_id: u64, understanding: VisionUnderstandingView) -> bool {
        let mut runtime = self.0.lock().expect("perception runtime lock");
        if runtime.session_id != session_id
            || runtime.phase != PerceptionRuntimePhase::VisualUnderstanding
        {
            return false;
        }
        runtime.phase = PerceptionRuntimePhase::LocalObservation;
        runtime.understanding = Some(understanding);
        runtime.vision_error = None;
        runtime.cancellation = None;
        true
    }

    fn fail_visual(&self, session_id: u64, message: String) -> bool {
        let mut runtime = self.0.lock().expect("perception runtime lock");
        if runtime.session_id != session_id
            || runtime.phase != PerceptionRuntimePhase::VisualUnderstanding
        {
            return false;
        }
        runtime.phase = PerceptionRuntimePhase::LocalObservation;
        runtime.vision_error = Some(message);
        runtime.cancellation = None;
        true
    }

    fn finish_assist(&self, session_id: u64) -> bool {
        let mut runtime = self.0.lock().expect("perception runtime lock");
        if runtime.session_id != session_id
            || runtime.source != Some(PerceptionSessionSource::Assist)
        {
            return false;
        }
        runtime.phase = PerceptionRuntimePhase::Idle;
        runtime.source = None;
        runtime.cancellation = None;
        true
    }

    fn finish_manual(&self, session_id: u64) -> bool {
        let mut runtime = self.0.lock().expect("perception runtime lock");
        if runtime.session_id != session_id
            || runtime.source != Some(PerceptionSessionSource::Manual)
            || runtime.phase != PerceptionRuntimePhase::LocalObservation
        {
            return false;
        }
        runtime.phase = PerceptionRuntimePhase::Idle;
        runtime.cancellation = None;
        true
    }

    fn stop_session(&self, session_id: u64) {
        let mut runtime = self.0.lock().expect("perception runtime lock");
        if runtime.session_id != session_id {
            return;
        }
        if let Some(cancellation) = runtime.cancellation.take() {
            cancellation.cancel();
        }
        runtime.phase = PerceptionRuntimePhase::Idle;
        runtime.source = None;
        runtime.snapshot = None;
        runtime.understanding = None;
        runtime.vision_error = None;
    }

    fn stop(&self) {
        let mut runtime = self.0.lock().expect("perception runtime lock");
        if let Some(cancellation) = runtime.cancellation.take() {
            cancellation.cancel();
        }
        runtime.session_id = runtime.session_id.wrapping_add(1);
        runtime.phase = PerceptionRuntimePhase::Idle;
        runtime.source = None;
        runtime.snapshot = None;
        runtime.understanding = None;
        runtime.vision_error = None;
    }

    #[cfg(test)]
    fn phase(&self) -> PerceptionRuntimePhase {
        self.0.lock().expect("perception runtime lock").phase
    }

    #[cfg(test)]
    fn snapshot(&self) -> Option<perception::ObservationSnapshot> {
        self.0
            .lock()
            .expect("perception runtime lock")
            .snapshot
            .clone()
    }

    fn view_data(
        &self,
    ) -> (
        PerceptionRuntimePhase,
        Option<PerceptionSessionSource>,
        Option<perception::ObservationSnapshot>,
        Option<VisionUnderstandingView>,
        Option<String>,
    ) {
        let runtime = self.0.lock().expect("perception runtime lock");
        (
            runtime.phase,
            runtime.source,
            runtime.snapshot.clone(),
            runtime.understanding.clone(),
            runtime.vision_error.clone(),
        )
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProviderSettingsView {
    routes: Vec<ModelRouteView>,
    persistence_warning: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModelRouteView {
    id: &'static str,
    label: &'static str,
    base_url: String,
    model: Option<String>,
    auth_mode: settings::ProviderAuthMode,
    has_api_key: bool,
    key_source: Option<&'static str>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModelRouteInput {
    route_id: String,
    base_url: String,
    api_key: Option<String>,
    model: Option<String>,
    auth_mode: settings::ProviderAuthMode,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModelListInput {
    route_id: String,
    base_url: String,
    api_key: Option<String>,
    auth_mode: settings::ProviderAuthMode,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AudioSettingsView {
    microphone_enabled: bool,
    input_device_id: Option<String>,
    recognition_language: String,
    tts_enabled: bool,
    tts_voice: String,
    tts_engine: settings::TtsEngine,
    local_tts_url: String,
    persistence_warning: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AudioSettingsInput {
    microphone_enabled: bool,
    input_device_id: Option<String>,
    recognition_language: String,
    tts_enabled: bool,
    tts_voice: String,
    tts_engine: settings::TtsEngine,
    local_tts_url: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LocalTtsStatusView {
    ready: bool,
    message: String,
    device: Option<String>,
    sample_rate: Option<u32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PerceptionSettingsView {
    mode: settings::PerceptionMode,
    onboarding_completed: bool,
    persistence_warning: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PerceptionSettingsInput {
    mode: settings::PerceptionMode,
    onboarding_completed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProactiveSettingsView {
    enabled: bool,
    quiet_start_hour: u8,
    quiet_end_hour: u8,
    persistence_warning: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProactiveSettingsInput {
    enabled: bool,
    quiet_start_hour: u8,
    quiet_end_hour: u8,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentPermissionsView {
    command_mode: settings::AgentPermissionMode,
    persistence_warning: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentPermissionsInput {
    command_mode: settings::AgentPermissionMode,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ActionDirectoryView {
    directory: Option<String>,
    persistence_warning: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActionDirectoryInput {
    directory: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CustomInstructionsView {
    instructions: Option<String>,
    persistence_warning: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CustomInstructionsInput {
    instructions: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CodexSettingsView {
    enabled: bool,
    executable: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    persistence_warning: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CodexSettingsInput {
    enabled: bool,
    executable: Option<String>,
    model: Option<String>,
    effort: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WeChatSettingsView {
    enabled: bool,
    owner_user_id: Option<String>,
    has_credentials: bool,
    online: bool,
    status: Option<String>,
    persistence_warning: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WeChatSettingsInput {
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum ProactiveFeedbackInput {
    Dismiss,
    OpenChat,
}

impl From<ProactiveFeedbackInput> for proactive::ProactiveFeedback {
    fn from(value: ProactiveFeedbackInput) -> Self {
        match value {
            ProactiveFeedbackInput::Dismiss => Self::Dismiss,
            ProactiveFeedbackInput::OpenChat => Self::OpenChat,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum PerceptionRuntimeStatus {
    Disabled,
    Idle,
    AssistIdle,
    LocalObservation,
    VisualUnderstanding,
    AssistObservation,
    AssistUnderstanding,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PerceptionRuntimeView {
    status: PerceptionRuntimeStatus,
    snapshot: Option<perception::ObservationSnapshot>,
    understanding: Option<VisionUnderstandingView>,
    vision_error: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct VisionUnderstandingView {
    content: String,
    model: String,
    completed_at_ms: u64,
    latency_ms: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TtsSynthesisInput {
    request_id: String,
    text: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TtsSynthesisOutput {
    request_id: String,
    audio_base64: String,
    latency_ms: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CorrectMemoryInput {
    memory_id: String,
    subject: String,
    content: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HardDeleteMemoryInput {
    memory_id: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MemoryExportDocument {
    format_version: u8,
    exported_at_unix_ms: u64,
    memories: Vec<storage::memory::MemoryRecord>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MemoryExportResult {
    path: String,
    memory_count: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MemoryIndexRebuildResult {
    indexed_count: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProviderModel {
    id: String,
    owned_by: Option<String>,
}

#[derive(Deserialize)]
struct ModelListResponse {
    data: Vec<ModelListItem>,
}

#[derive(Deserialize)]
struct ModelListItem {
    id: String,
    owned_by: Option<String>,
}

struct VisionExecutionConfig {
    base_url: String,
    model: String,
    auth_mode: settings::ProviderAuthMode,
    api_key: Option<String>,
    recorder: Arc<dyn CallRecorder>,
}

enum ApiKeySource {
    Credential,
    Environment,
    LegacyMiMo,
}

#[derive(Clone, Copy)]
enum ModelRouteId {
    Code,
    Vision,
    Tts,
    SessionTitle,
}

impl ModelRouteId {
    const ALL: [Self; 4] = [
        Self::Code,
        Self::Vision,
        Self::Tts,
        Self::SessionTitle,
    ];

    fn parse(value: &str) -> Result<Self, String> {
        match value.trim() {
            "code" => Ok(Self::Code),
            "vision" => Ok(Self::Vision),
            "tts" => Ok(Self::Tts),
            "session_title" => Ok(Self::SessionTitle),
            _ => Err("未知的模型能力路由。".to_string()),
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Vision => "vision",
            Self::Tts => "tts",
            Self::SessionTitle => "session_title",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Code => "Agent 推理",
            Self::Vision => "视觉理解",
            Self::Tts => "语音合成",
            Self::SessionTitle => "会话命名",
        }
    }

    fn credential_target(self) -> String {
        format!("you-ai.provider.{}.api-key", self.id())
    }

    fn credential_account(self) -> String {
        format!("You AI {} Provider API Key", self.label())
    }

    fn environment_variable(self) -> &'static str {
        match self {
            Self::Code => "YOU_AI_CODE_API_KEY",
            Self::Vision => "YOU_AI_VISION_API_KEY",
            Self::Tts => "YOU_AI_TTS_API_KEY",
            Self::SessionTitle => "YOU_AI_SESSION_TITLE_API_KEY",
        }
    }

    fn route<'a>(self, routes: &'a settings::ModelRoutes) -> &'a settings::ModelRoute {
        match self {
            Self::Code => &routes.code,
            Self::Vision => &routes.vision,
            Self::Tts => &routes.tts,
            Self::SessionTitle => &routes.session_title,
        }
    }

    fn route_mut<'a>(self, routes: &'a mut settings::ModelRoutes) -> &'a mut settings::ModelRoute {
        match self {
            Self::Code => &mut routes.code,
            Self::Vision => &mut routes.vision,
            Self::Tts => &mut routes.tts,
            Self::SessionTitle => &mut routes.session_title,
        }
    }
}

fn memory_storage(state: &StorageState) -> Result<Arc<storage::Storage>, String> {
    match &state.0 {
        Ok(storage) => Ok(Arc::clone(storage)),
        Err(error) => Err(format!("记忆服务不可用：{error}")),
    }
}

#[tauri::command]
fn list_memories(
    state: State<'_, StorageState>,
) -> Result<Vec<storage::memory::MemoryRecord>, String> {
    memory_storage(&state)?.list_active_memories(200)
}

#[tauri::command]
fn get_usage_stats(
    state: State<'_, StorageState>,
) -> Result<storage::UsageStatsView, String> {
    memory_storage(&state)?.usage_stats()
}

#[tauri::command]
async fn correct_memory(
    state: State<'_, StorageState>,
    input: CorrectMemoryInput,
) -> Result<storage::memory::MemoryRecord, String> {
    let storage = memory_storage(&state)?;
    let corrected_storage = Arc::clone(&storage);
    let corrected = tauri::async_runtime::spawn_blocking(move || {
        let existing = corrected_storage
            .get_memory(&input.memory_id)?
            .ok_or_else(|| "待纠正的记忆不存在。".to_string())?;
        let replacement = storage::memory::NewMemory {
            memory_type: &existing.memory_type,
            content: input.content.trim(),
            subject: input.subject.trim(),
            source_event_id: existing.source_event_id.as_deref(),
            confidence: existing.confidence,
            importance: existing.importance,
            sensitivity: &existing.sensitivity,
            valid_from: Some(&existing.valid_from),
            valid_to: existing.valid_to.as_deref(),
        };
        corrected_storage.supersede_memory(&input.memory_id, replacement, "用户在记忆管理中纠正")
    })
    .await
    .map_err(|error| format!("记忆纠正任务异常退出：{error}"))??;

    let indexing_storage = storage;
    tauri::async_runtime::spawn(async move {
        let _ = tauri::async_runtime::spawn_blocking(move || {
            indexing_storage.index_pending_memory_embeddings(8)
        })
        .await;
    });

    Ok(corrected)
}

#[tauri::command]
async fn hard_delete_memory(
    state: State<'_, StorageState>,
    input: HardDeleteMemoryInput,
) -> Result<storage::memory::MemoryDeletionReceipt, String> {
    memory_bridge::diag_log(&format!(
        "hard_delete_memory invoked: id={}",
        input.memory_id
    ));
    let storage = memory_storage(&state)?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        storage.hard_delete_memory_chain(&input.memory_id)
    })
    .await
    .map_err(|error| format!("记忆删除任务异常退出：{error}"))?;
    memory_bridge::diag_log(&format!(
        "hard_delete_memory result: {}",
        result.as_ref().map(|_| "ok").unwrap_or("err")
    ));
    result
}

#[tauri::command]
async fn rebuild_memory_index(
    state: State<'_, StorageState>,
) -> Result<MemoryIndexRebuildResult, String> {
    let storage = memory_storage(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        storage.rebuild_memory_vector_index()?;
        let mut indexed_count = 0;
        loop {
            let indexed = storage.index_pending_memory_embeddings(200)?;
            indexed_count += indexed;
            if indexed < 200 {
                break;
            }
        }
        Ok(MemoryIndexRebuildResult { indexed_count })
    })
    .await
    .map_err(|error| format!("记忆索引重建任务异常退出：{error}"))?
}

#[tauri::command]
fn export_memories(
    app: tauri::AppHandle,
    state: State<'_, StorageState>,
) -> Result<MemoryExportResult, String> {
    let memories = memory_storage(&state)?.list_active_memories(200)?;
    let exported_at_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("系统时间异常，无法导出记忆：{error}"))?
        .as_millis()
        .min(u128::from(u64::MAX)) as u64;
    let document = MemoryExportDocument {
        format_version: 1,
        exported_at_unix_ms,
        memories,
    };
    let bytes = serde_json::to_vec_pretty(&document)
        .map_err(|error| format!("无法生成记忆导出文件：{error}"))?;
    let export_dir = app
        .path()
        .document_dir()
        .map_err(|error| format!("无法定位文档目录：{error}"))?
        .join("You AI Exports");
    fs::create_dir_all(&export_dir).map_err(|error| format!("无法创建记忆导出目录：{error}"))?;
    let export_path = export_dir.join(format!("you-ai-memories-{exported_at_unix_ms}.json"));
    fs::write(&export_path, bytes).map_err(|error| format!("无法写入记忆导出文件：{error}"))?;

    Ok(MemoryExportResult {
        path: export_path.display().to_string(),
        memory_count: document.memories.len(),
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BuildHermesMemoryContextInput {
    hermes_session_id: Option<String>,
    user_text: String,
}

#[tauri::command]
fn diag_frontend_log(message: String) {
    memory_bridge::diag_log(&format!("frontend: {message}"));
}

#[tauri::command]
async fn build_hermes_memory_context(
    state: State<'_, StorageState>,
    input: BuildHermesMemoryContextInput,
) -> Result<memory_bridge::MemoryContextPack, String> {
    memory_bridge::diag_log("build_hermes_memory_context entered");
    let storage = memory_storage(&state)?;
    let hermes_session_id = input.hermes_session_id.clone();
    let user_text = input.user_text.clone();
    let pack = tauri::async_runtime::spawn_blocking(move || {
        memory_bridge::build_context_pack(&storage, hermes_session_id.as_deref(), &user_text)
    })
    .await
    .map_err(|error| format!("构建记忆上下文任务异常退出：{error}"))??;
    memory_bridge::diag_log(&format!(
        "build_hermes_memory_context invoked: recalled={} injection_len={}",
        pack.memories.len(),
        pack.prompt_injection.chars().count()
    ));
    Ok(pack)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExtractMemoryCandidatesInput {
    hermes_session_id: Option<String>,
    conversation_id: Option<String>,
    source_user_message_id: Option<String>,
    source_assistant_message_id: Option<String>,
    user_text: String,
    assistant_reply: String,
}

#[tauri::command]
fn extract_memory_candidates(
    app: tauri::AppHandle,
    provider_state: State<'_, std::sync::Arc<ProviderState>>,
    storage_state: State<'_, StorageState>,
    input: ExtractMemoryCandidatesInput,
) -> Result<(), String> {
    let reply = input.assistant_reply.trim();
    memory_bridge::diag_log(&format!(
        "extract_memory_candidates invoked: reply_len={} user_len={}",
        reply.chars().count(),
        input.user_text.chars().count()
    ));
    if reply.is_empty() {
        return Ok(());
    }
    let Some(config) = memory_extraction_config(&provider_state) else {
        memory_bridge::diag_log("memory extraction skipped: agent/code route model or API key not configured");
        return Ok(());
    };
    let storage = memory_storage(&storage_state)?.clone();
    tauri::async_runtime::spawn(memory_bridge::process_completed_turn(
        Some(app),
        storage,
        config,
        input.hermes_session_id,
        input.conversation_id,
        input.source_user_message_id,
        input.source_assistant_message_id,
        input.user_text,
        reply.to_string(),
    ));
    Ok(())
}

fn memory_extraction_config(
    state: &ProviderState,
) -> Option<memory_bridge::MemoryExtractionConfig> {
    let route = state
        .settings
        .lock()
        .expect("provider settings lock")
        .model_routes
        .code
        .clone();
    let model = route.model.clone()?;
    let api_key = route_api_key(ModelRouteId::Code, &route).ok()?.0;
    Some(memory_bridge::MemoryExtractionConfig {
        base_url: route.base_url,
        model,
        auth_mode: route.auth_mode,
        api_key,
    })
}

/// 自研 Agent 内核（rig）配置：复用 code 路由（与记忆提炼/播报精炼同源）。
pub(crate) fn agent_config(
    state: &ProviderState,
    storage: std::sync::Arc<storage::Storage>,
    current_expression: Option<String>,
    codex: Option<std::sync::Arc<codex::CodexManager>>,
    minecraft: Option<std::sync::Arc<minecraft::MinecraftManager>>,
) -> Result<agent::AgentConfig, String> {
    let settings = state.settings.lock().expect("provider settings lock");
    let route = settings.model_routes.code.clone();
    let model = route
        .model
        .clone()
        .ok_or_else(|| "Agent 模型未配置，请在设置中启用。".to_string())?;
    let api_key = route_api_key(ModelRouteId::Code, &route)?.0;
    let data_dir = storage::default_data_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let enabled_skills = settings.enabled_skills.clone();
    // 技能即工具：preamble 只注入轻量清单提示模型可用技能，正文由技能工具按需加载。
    let skill_context = skills::build_skill_catalog(&data_dir, &enabled_skills);
    let enabled_skill_packages = skills::list_enabled_skills(&data_dir, &enabled_skills);
    let tavily_api_key = read_tavily_api_key();
    Ok(agent::AgentConfig {
        base_url: route.base_url,
        auth_mode: route.auth_mode,
        api_key,
        model,
        custom_instructions: settings.custom_instructions.clone(),
        tavily_api_key,
        command_mode: settings.agent_permissions.command_mode,
        skill_context,
        enabled_skills: enabled_skill_packages,
        mcp_servers: settings.mcp_servers.clone(),
        default_directory: settings.agent_permissions.default_directory.clone(),
        current_expression,
        // 设置里关闭 Codex 时不注册 coding_agent/codex_projects 工具。
        codex: if settings.codex.enabled { codex } else { None },
        // 设置里关闭 Minecraft 时不注册 minecraft_companion 工具。
        minecraft: if settings.minecraft.enabled { minecraft } else { None },
        extra_preamble: None,
        max_turns: None,
        storage,
    })
}

#[tauri::command]
async fn agent_submit(
    app: tauri::AppHandle,
    provider_state: State<'_, std::sync::Arc<ProviderState>>,
    storage_state: State<'_, StorageState>,
    agent_state: State<'_, std::sync::Arc<agent::AgentState>>,
    mcp_runtime: State<'_, std::sync::Arc<mcp::McpRuntime>>,
    codex_manager: State<'_, std::sync::Arc<codex::CodexManager>>,
    minecraft_manager: State<'_, std::sync::Arc<minecraft::MinecraftManager>>,
    expression_state: State<'_, ExpressionState>,
    key: String,
    text: String,
    storage_text: String,
) -> Result<String, String> {
    let storage = storage_state.0.as_ref().map_err(Clone::clone)?.clone();
    let expression = expression_state
        .0
        .lock()
        .expect("expression state lock")
        .clone();
    let config = agent_config(&provider_state, storage, expression, Some(codex_manager.inner().clone()), Some(minecraft_manager.inner().clone()))?;
    let engine = agent::AgentEngine::new(app, config, agent_state.inner().clone(), mcp_runtime.inner().clone());
    engine.submit(key, text, storage_text).await
}

/// P8-003：前端解析到模型表情标记后上报当前表情（白名单校验，非法值拒绝）。
#[tauri::command]
fn report_avatar_expression(
    expression_state: State<'_, ExpressionState>,
    expression: String,
) -> Result<(), String> {
    let expression = expression.trim();
    if !agent::EXPRESSION_KEYS.contains(&expression) {
        return Err("未知的表情状态。".to_string());
    }
    *expression_state.0.lock().expect("expression state lock") = Some(expression.to_string());
    Ok(())
}

#[tauri::command]
fn agent_interrupt(
    agent_state: State<'_, std::sync::Arc<agent::AgentState>>,
    key: String,
) -> Result<(), String> {
    let inner = agent_state.inner.lock().expect("agent state lock");
    if let Some(runtime) = inner.conversations.get(&key) {
        if let Some(cancel) = &runtime.cancel {
            let _ = cancel.send(true);
        }
    }
    Ok(())
}

#[tauri::command]
fn agent_approval_respond(
    agent_state: State<'_, std::sync::Arc<agent::AgentState>>,
    approval_id: String,
    decision: bool,
) -> Result<(), String> {
    let sender = agent_state
        .approvals
        .lock()
        .expect("approvals lock")
        .remove(&approval_id)
        .ok_or_else(|| "审批不存在或已过期。".to_string())?;
    let _ = sender.send(decision);
    Ok(())
}

#[tauri::command]
fn agent_list_conversations(
    storage_state: State<'_, StorageState>,
) -> Result<Vec<agent::AgentConversationSummary>, String> {
    let storage = memory_storage(&storage_state)?;
    storage
        .list_conversations(50)
        .map(|rows| {
            rows.into_iter()
                .map(|row| agent::AgentConversationSummary {
                    id: row.id,
                    title: row.title,
                    updated_at: row.updated_at,
                    last_message_preview: row.last_message_preview,
                })
                .collect()
        })
}

#[tauri::command]
fn agent_conversation_history(
    storage_state: State<'_, StorageState>,
    conversation_id: String,
) -> Result<Vec<agent::AgentHistoryMessage>, String> {
    let storage = memory_storage(&storage_state)?;
    storage
        .conversation_history(&conversation_id, 200)
        .map(|rows| {
            rows.into_iter()
                .map(|row| agent::AgentHistoryMessage {
                    id: row.id,
                    role: row.role,
                    content: row.content,
                    created_at: row.created_at,
                })
                .collect()
        })
}

#[tauri::command]
fn agent_close_conversation(
    agent_state: State<'_, std::sync::Arc<agent::AgentState>>,
    key: String,
) -> Result<(), String> {
    let mut inner = agent_state.inner.lock().expect("agent state lock");
    // 只解绑运行时，不归档（会话切换/新建不应让历史从列表消失）。
    inner.conversations.remove(&key);
    if inner.active_key.as_deref() == Some(&key) {
        inner.active_key = None;
    }
    Ok(())
}

#[tauri::command]
fn agent_resume_conversation(
    app: tauri::AppHandle,
    provider_state: State<'_, std::sync::Arc<ProviderState>>,
    storage_state: State<'_, StorageState>,
    agent_state: State<'_, std::sync::Arc<agent::AgentState>>,
    mcp_runtime: State<'_, std::sync::Arc<mcp::McpRuntime>>,
    key: String,
    conversation_id: String,
) -> Result<(), String> {
    let storage = storage_state.0.as_ref().map_err(Clone::clone)?.clone();
    let config = agent_config(&provider_state, storage, None, None, None)?;
    let engine = agent::AgentEngine::new(app, config, agent_state.inner().clone(), mcp_runtime.inner().clone());
    engine.resume_conversation(&key, &conversation_id)
}

/// Codex 编码任务历史（设置/任务面板展示用）。
#[tauri::command]
fn codex_session_history(
    storage_state: State<'_, StorageState>,
    limit: Option<u32>,
) -> Result<Vec<storage::CodexSessionRow>, String> {
    let storage = storage_state.0.as_ref().map_err(Clone::clone)?;
    storage.list_codex_sessions(limit.unwrap_or(20).min(100) as usize)
}

#[tauri::command]
fn agent_delete_conversation(
    agent_state: State<'_, std::sync::Arc<agent::AgentState>>,
    storage_state: State<'_, StorageState>,
    conversation_id: String,
) -> Result<(), String> {
    let storage = memory_storage(&storage_state)?.clone();
    let mut inner = agent_state.inner.lock().expect("agent state lock");
    inner.conversations.retain(|_, runtime| runtime.id != conversation_id);
    storage.delete_conversation(&conversation_id)
}

#[tauri::command]
fn mcp_list(state: State<'_, std::sync::Arc<ProviderState>>) -> Vec<settings::McpServerConfig> {
    state
        .settings
        .lock()
        .expect("provider settings lock")
        .mcp_servers
        .clone()
}

#[tauri::command]
fn mcp_add(
    state: State<'_, std::sync::Arc<ProviderState>>,
    input: settings::McpServerConfig,
) -> Result<Vec<settings::McpServerConfig>, String> {
    if input.name.trim().is_empty() {
        return Err("MCP 服务器名称不能为空。".to_string());
    }
    match input.transport_kind.as_str() {
        "stdio" => {
            if input.command.as_deref().map_or(true, |value| value.trim().is_empty()) {
                return Err("stdio 服务器需要启动命令。".to_string());
            }
        }
        "http" => {
            let url = input.url.as_deref().ok_or_else(|| "http 服务器需要服务地址。".to_string())?;
            let parsed = url::Url::parse(url).map_err(|_| "http 服务地址无效。".to_string())?;
            if parsed.scheme() != "http" && parsed.scheme() != "https" {
                return Err("http 服务地址必须是 http/https。".to_string());
            }
        }
        other => return Err(format!("不支持的传输类型：{other}")),
    }
    let mut servers = state
        .settings
        .lock()
        .expect("provider settings lock")
        .mcp_servers
        .clone();
    if servers.iter().any(|server| server.name == input.name) {
        return Err(format!("MCP 服务器「{}」已存在。", input.name));
    }
    servers.push(input);
    let updated = {
        let persisted = state.settings.lock().expect("provider settings lock");
        let mut persisted = persisted.clone();
        persisted.mcp_servers = servers.clone();
        persisted
    };
    state.persist_settings(updated)?;
    Ok(servers)
}

#[tauri::command]
fn mcp_set_enabled(
    state: State<'_, std::sync::Arc<ProviderState>>,
    mcp_runtime: State<'_, std::sync::Arc<mcp::McpRuntime>>,
    name: String,
    enabled: bool,
) -> Result<Vec<settings::McpServerConfig>, String> {
    if !enabled {
        mcp_runtime.disconnect(&name);
    }
    let servers = {
        let persisted = state.settings.lock().expect("provider settings lock");
        let mut updated = persisted.clone();
        if let Some(server) = updated.mcp_servers.iter_mut().find(|server| server.name == name) {
            server.enabled = enabled;
        }
        let servers = updated.mcp_servers.clone();
        state.persist_settings(updated)?;
        servers
    };
    Ok(servers)
}

#[tauri::command]
fn mcp_delete(
    state: State<'_, std::sync::Arc<ProviderState>>,
    mcp_runtime: State<'_, std::sync::Arc<mcp::McpRuntime>>,
    name: String,
) -> Result<Vec<settings::McpServerConfig>, String> {
    mcp_runtime.disconnect(&name);
    let servers = {
        let persisted = state.settings.lock().expect("provider settings lock");
        let mut updated = persisted.clone();
        updated.mcp_servers.retain(|server| server.name != name);
        let servers = updated.mcp_servers.clone();
        state.persist_settings(updated)?;
        servers
    };
    Ok(servers)
}

fn tavily_credential() -> Result<keyring::Entry, String> {
    keyring::Entry::new_with_target(
        TAVILY_CREDENTIAL_TARGET,
        MIMO_CREDENTIAL_SERVICE,
        TAVILY_CREDENTIAL_ACCOUNT,
    )
    .map_err(|error| format!("无法访问 Windows 凭据管理器：{error}"))
}

/// 读取 Tavily Key（凭据管理器）；读取失败按未配置处理（搜索工具自动缺席）。
pub(crate) fn read_tavily_api_key() -> Option<String> {
    let credential = tavily_credential().ok()?;
    match credential.get_password() {
        Ok(key) if !key.trim().is_empty() => Some(key),
        _ => None,
    }
}

/// 回显掩码，避免完整密钥进入前端状态。
fn mask_api_key(key: &str) -> String {
    if key.len() <= 8 {
        "****".to_string()
    } else {
        format!("{}…{}", &key[..4], &key[key.len() - 4..])
    }
}

/// 启动迁移：历史版本把 Tavily Key 明文存在 settings.json，发现即搬进凭据管理器
/// 并清空配置字段（写凭据失败时保留原状，下次启动重试）。
fn migrate_tavily_key_to_credential(state: &ProviderState) {
    let legacy = state
        .settings
        .lock()
        .expect("provider settings lock")
        .tavily_api_key
        .clone()
        .filter(|key| !key.trim().is_empty());
    let Some(key) = legacy else { return };
    let Ok(credential) = tavily_credential() else { return };
    if credential.set_password(&key).is_err() {
        return;
    }
    let updated = {
        let persisted = state.settings.lock().expect("provider settings lock");
        let mut persisted = persisted.clone();
        persisted.tavily_api_key = None;
        persisted
    };
    let _ = state.persist_settings(updated);
    memory_bridge::diag_log("[tavily] api key migrated from settings.json to credential manager");
}

#[tauri::command]
fn get_tavily_api_key(_state: State<'_, std::sync::Arc<ProviderState>>) -> Option<String> {
    read_tavily_api_key().map(|key| mask_api_key(&key))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TavilyKeyInput {
    api_key: Option<String>,
}

#[tauri::command]
async fn save_tavily_api_key(
    state: State<'_, std::sync::Arc<ProviderState>>,
    input: TavilyKeyInput,
) -> Result<Option<String>, String> {
    let api_key = input.api_key.as_deref().map(str::trim).filter(|key| !key.is_empty());
    if let Some(key) = api_key {
        // 保存前做一次连通性验证：key 无效（401）时立即反馈，避免填错后
        // 搜索/子代理全部「搜索失败」却查不到原因。
        validate_tavily_key(key).await?;
    }
    let credential = tavily_credential()?;
    match api_key {
        Some(key) => credential
            .set_password(key)
            .map_err(|error| format!("无法保存 Tavily API Key：{error}"))?,
        None => match credential.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(error) => return Err(format!("无法移除 Tavily API Key：{error}")),
        },
    }
    // 兜底清理历史明文（若迁移尚未发生）。
    if state
        .settings
        .lock()
        .expect("provider settings lock")
        .tavily_api_key
        .is_some()
    {
        let updated = {
            let persisted = state.settings.lock().expect("provider settings lock");
            let mut persisted = persisted.clone();
            persisted.tavily_api_key = None;
            persisted
        };
        state.persist_settings(updated)?;
    }
    Ok(read_tavily_api_key().map(|key| mask_api_key(&key)))
}

/// 用给定 key 调一次 Tavily /search 验证有效性（不保存结果）。
async fn validate_tavily_key(key: &str) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|error| format!("无法创建 Tavily 验证请求：{error}"))?;
    let response = client
        .post("https://api.tavily.com/search")
        .json(&serde_json::json!({ "query": "test", "max_results": 1, "search_depth": "basic" }))
        .header("Authorization", format!("Bearer {key}"))
        .send()
        .await
        .map_err(|error| {
            if error.is_timeout() {
                "Tavily 连接超时（可能需要代理或网络检查）。".to_string()
            } else {
                format!("Tavily 请求失败：{error}")
            }
        })?;
    match response.status() {
        status if status.is_success() => Ok(()),
        reqwest::StatusCode::UNAUTHORIZED => Err("Tavily API Key 无效（401），请检查是否复制完整、是否有空格，或在 tavily.com 控制台重新生成。".to_string()),
        status => Err(format!("Tavily 返回 {status}，key 可能额度用尽或服务异常。")),
    }
}

#[tauri::command]
fn skill_list(state: State<'_, std::sync::Arc<ProviderState>>) -> Result<Vec<skills::SkillPackage>, String> {
    let enabled = state
        .settings
        .lock()
        .expect("provider settings lock")
        .enabled_skills
        .clone();
    let data_dir = storage::default_data_dir()?;
    Ok(skills::scan_skills(&data_dir, &enabled))
}

#[tauri::command]
fn skill_set_enabled(
    state: State<'_, std::sync::Arc<ProviderState>>,
    name: String,
    enabled: bool,
) -> Result<Vec<skills::SkillPackage>, String> {
    // 技能名 = 工具名：与内置工具同名会顶替内置实现并绕过审批门，拒绝启用。
    if enabled && agent_tools::builtin_tool_names().contains(&name) {
        return Err(format!("技能名「{name}」与内置工具重名，请改名后再启用。"));
    }
    let updated = {
        let persisted = state.settings.lock().expect("provider settings lock");
        let mut persisted = persisted.clone();
        if enabled {
            if !persisted.enabled_skills.contains(&name) {
                persisted.enabled_skills.push(name.clone());
            }
        } else {
            persisted.enabled_skills.retain(|item| item != &name);
        }
        persisted
    };
    state.persist_settings(updated)?;
    let enabled = state
        .settings
        .lock()
        .expect("provider settings lock")
        .enabled_skills
        .clone();
    let data_dir = storage::default_data_dir()?;
    Ok(skills::scan_skills(&data_dir, &enabled))
}

#[tauri::command]
fn skill_import(
    state: State<'_, std::sync::Arc<ProviderState>>,
    source: String,
) -> Result<Vec<skills::SkillPackage>, String> {
    let data_dir = storage::default_data_dir()?;
    skills::import_skill(&data_dir, std::path::Path::new(&source))?;
    let enabled = state
        .settings
        .lock()
        .expect("provider settings lock")
        .enabled_skills
        .clone();
    Ok(skills::scan_skills(&data_dir, &enabled))
}

#[tauri::command]
fn skill_delete(
    state: State<'_, std::sync::Arc<ProviderState>>,
    name: String,
) -> Result<Vec<skills::SkillPackage>, String> {
    let data_dir = storage::default_data_dir()?;
    skills::delete_skill(&data_dir, &name)?;
    let updated = {
        let persisted = state.settings.lock().expect("provider settings lock");
        let mut persisted = persisted.clone();
        persisted.enabled_skills.retain(|item| item != &name);
        persisted
    };
    state.persist_settings(updated)?;
    let enabled = state
        .settings
        .lock()
        .expect("provider settings lock")
        .enabled_skills
        .clone();
    Ok(skills::scan_skills(&data_dir, &enabled))
}

#[tauri::command]
fn skill_choose_folder() -> Result<Option<String>, String> {
    pick_folder_dialog()
}

#[tauri::command]
fn cron_list_jobs(storage_state: State<'_, StorageState>) -> Result<Vec<storage::CronJobRow>, String> {
    memory_storage(&storage_state)?.list_cron_jobs()
}

#[tauri::command]
fn cron_create_job(
    storage_state: State<'_, StorageState>,
    input: storage::NewCronJobInput,
) -> Result<String, String> {
    memory_storage(&storage_state)?.create_cron_job(storage::NewCronJob {
        name: input.name.as_deref(),
        prompt: &input.prompt,
        schedule_kind: &input.schedule_kind,
        schedule_value: &input.schedule_value,
        // D-007：执行型任务此前被硬编码为 false，设置页无法创建。
        // 现在由调用方显式指定（前端默认提醒型，可勾选「到点执行」）。
        task: input.task,
    })
}

#[tauri::command]
fn cron_set_enabled(
    storage_state: State<'_, StorageState>,
    job_id: String,
    enabled: bool,
) -> Result<(), String> {
    memory_storage(&storage_state)?.set_cron_job_enabled(&job_id, enabled)
}

#[tauri::command]
fn cron_delete_job(
    storage_state: State<'_, StorageState>,
    job_id: String,
) -> Result<(), String> {
    memory_storage(&storage_state)?.delete_cron_job(&job_id)
}

#[tauri::command]
fn agent_active_conversation(
    agent_state: State<'_, std::sync::Arc<agent::AgentState>>,
) -> agent::AgentActiveConversation {
    let inner = agent_state.inner.lock().expect("agent state lock");
    let conversation_id = inner.active_key.as_deref().and_then(|key| {
        inner
            .conversations
            .get(key)
            .map(|runtime| runtime.id.clone())
    });
    let is_streaming = inner
        .active_key
        .as_deref()
        .and_then(|key| inner.conversations.get(key))
        .map_or(false, |runtime| runtime.streaming);
    agent::AgentActiveConversation {
        conversation_id,
        is_streaming,
    }
}

#[tauri::command]
fn agent_session_streaming(
    agent_state: State<'_, std::sync::Arc<agent::AgentState>>,
    conversation_id: String,
) -> bool {
    let inner = agent_state.inner.lock().expect("agent state lock");
    inner
        .conversations
        .values()
        .any(|runtime| runtime.streaming && runtime.id == conversation_id)
}

#[tauri::command]
fn agent_any_streaming(agent_state: State<'_, std::sync::Arc<agent::AgentState>>) -> bool {
    let inner = agent_state.inner.lock().expect("agent state lock");
    inner.conversations.values().any(|runtime| runtime.streaming)
}

fn mimo_credential() -> Result<keyring::Entry, String> {
    keyring::Entry::new_with_target(
        MIMO_CREDENTIAL_TARGET,
        MIMO_CREDENTIAL_SERVICE,
        MIMO_CREDENTIAL_ACCOUNT,
    )
    .map_err(|error| format!("无法访问 Windows 凭据管理器：{error}"))
}

fn mimo_api_key() -> Result<(String, ApiKeySource), String> {
    if let Ok(entry) = mimo_credential() {
        if let Ok(api_key) = entry.get_password() {
            if !api_key.trim().is_empty() {
                return Ok((api_key, ApiKeySource::Credential));
            }
        }
    }

    match std::env::var(MIMO_API_KEY_ENV) {
        Ok(api_key) if !api_key.trim().is_empty() => Ok((api_key, ApiKeySource::Environment)),
        _ => Err("尚未配置 MiMo API Key，请在设置中保存。".to_string()),
    }
}

fn route_credential(route: ModelRouteId) -> Result<keyring::Entry, String> {
    let target = route.credential_target();
    let account = route.credential_account();
    keyring::Entry::new_with_target(&target, MIMO_CREDENTIAL_SERVICE, &account)
        .map_err(|error| format!("无法访问 Windows 凭据管理器：{error}"))
}

fn route_api_key(
    route_id: ModelRouteId,
    route: &settings::ModelRoute,
) -> Result<(Option<String>, Option<ApiKeySource>), String> {
    if route.auth_mode == settings::ProviderAuthMode::None {
        return Ok((None, None));
    }
    if let Ok(entry) = route_credential(route_id) {
        if let Ok(api_key) = entry.get_password() {
            if !api_key.trim().is_empty() {
                return Ok((Some(api_key), Some(ApiKeySource::Credential)));
            }
        }
    }
    if let Ok(api_key) = std::env::var(route_id.environment_variable()) {
        if !api_key.trim().is_empty() {
            return Ok((Some(api_key), Some(ApiKeySource::Environment)));
        }
    }
    // 保留 schema v4 的 MiMo 凭据作为只读回退，避免升级后立刻失联。
    if route.base_url == MIMO_DEFAULT_BASE_URL {
        if let Ok((api_key, _)) = mimo_api_key() {
            return Ok((Some(api_key), Some(ApiKeySource::LegacyMiMo)));
        }
    }
    Err(format!(
        "{}路由尚未配置 API Key，请在模型编队中保存。",
        route_id.label()
    ))
}

fn replace_route_api_key(route: ModelRouteId, api_key: &str) -> Result<Option<String>, String> {
    let credential = route_credential(route)?;
    let previous = match credential.get_password() {
        Ok(password) => Some(password),
        Err(keyring::Error::NoEntry) => None,
        Err(error) => return Err(format!("无法读取原 API Key：{error}")),
    };

    credential
        .set_password(api_key)
        .map_err(|error| format!("无法保存 API Key：{error}"))?;
    let verification_error = match credential.get_password() {
        Ok(persisted) if persisted == api_key => return Ok(previous),
        Ok(_) => "API Key 保存校验失败。".to_string(),
        Err(error) => format!("API Key 保存后无法从 Windows 凭据管理器读取：{error}"),
    };
    if let Err(rollback_error) = restore_route_api_key(route, previous.as_deref()) {
        return Err(format!(
            "{verification_error} 同时无法恢复原凭据：{rollback_error}"
        ));
    }
    Err(format!("{verification_error} 原凭据已恢复。"))
}

fn restore_route_api_key(route: ModelRouteId, previous: Option<&str>) -> Result<(), String> {
    let credential = route_credential(route)?;
    match previous {
        Some(password) => credential
            .set_password(password)
            .map_err(|error| format!("恢复原 API Key 失败：{error}")),
        None => match credential.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(format!("移除新 API Key 失败：{error}")),
        },
    }
}

fn normalize_model(model: Option<String>) -> Option<String> {
    model.and_then(|model| {
        let model = model.trim();
        (!model.is_empty()).then(|| model.to_string())
    })
}

fn normalize_submitted_api_key(api_key: Option<&str>) -> Option<String> {
    api_key
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(str::to_owned)
}

fn matches_saved_connection(
    saved_route: &settings::ModelRoute,
    base_url: &str,
    auth_mode: settings::ProviderAuthMode,
) -> bool {
    saved_route.base_url == base_url && saved_route.auth_mode == auth_mode
}

fn api_key_for_model_list(
    route_id: ModelRouteId,
    saved_route: &settings::ModelRoute,
    base_url: &str,
    auth_mode: settings::ProviderAuthMode,
    submitted_api_key: Option<String>,
) -> Result<Option<String>, String> {
    if auth_mode == settings::ProviderAuthMode::None {
        return Ok(None);
    }
    if let Some(api_key) = submitted_api_key {
        return Ok(Some(api_key));
    }
    if !matches_saved_connection(saved_route, base_url, auth_mode) {
        return Err("当前 URL 或鉴权方式与已保存连接不同，请输入此连接的 API Key。".to_string());
    }
    Ok(route_api_key(route_id, saved_route)?.0)
}

fn normalize_device_id(device_id: Option<String>) -> Result<Option<String>, String> {
    device_id
        .map(|device_id| {
            let device_id = device_id.trim();
            if device_id.len() > 512 {
                return Err("麦克风设备标识无效，请重新选择设备。".to_string());
            }
            Ok((!device_id.is_empty()).then(|| device_id.to_string()))
        })
        .transpose()
        .map(Option::flatten)
}

fn normalize_base_url(base_url: &str) -> Result<String, String> {
    settings::normalize_provider_base_url(base_url)
}

fn api_key_source_name(source: ApiKeySource) -> &'static str {
    match source {
        ApiKeySource::Credential => "credential",
        ApiKeySource::Environment => "environment",
        ApiKeySource::LegacyMiMo => "legacy_mimo",
    }
}

#[tauri::command]
fn get_provider_settings(state: State<'_, std::sync::Arc<ProviderState>>) -> ProviderSettingsView {
    let persisted = state.settings.lock().expect("provider settings lock");
    ProviderSettingsView {
        routes: ModelRouteId::ALL
            .into_iter()
            .map(|route_id| {
                let route = route_id.route(&persisted.model_routes);
                let key_source = route_api_key(route_id, route)
                    .ok()
                    .and_then(|(_, source)| source)
                    .map(api_key_source_name);
                ModelRouteView {
                    id: route_id.id(),
                    label: route_id.label(),
                    base_url: route.base_url.clone(),
                    model: route.model.clone(),
                    auth_mode: route.auth_mode,
                    has_api_key: key_source.is_some()
                        || route.auth_mode == settings::ProviderAuthMode::None,
                    key_source,
                }
            })
            .collect(),
        persistence_warning: state
            .load_warning
            .lock()
            .expect("provider warning lock")
            .clone(),
    }
}

#[tauri::command]
fn save_model_route(
    app: tauri::AppHandle,
    state: State<'_, std::sync::Arc<ProviderState>>,
    input: ModelRouteInput,
) -> Result<ProviderSettingsView, String> {
    let route_id = ModelRouteId::parse(&input.route_id)?;
    let base_url = normalize_base_url(&input.base_url)?;
    let submitted_api_key = normalize_submitted_api_key(input.api_key.as_deref());
    if input.auth_mode == settings::ProviderAuthMode::None && submitted_api_key.is_some() {
        return Err("不使用鉴权时不能保存 API Key。".to_string());
    }

    let (updated, saved_route) = {
        let persisted = state.settings.lock().expect("provider settings lock");
        let mut persisted = persisted.clone();
        let saved_route = route_id.route(&persisted.model_routes).clone();
        let route = route_id.route_mut(&mut persisted.model_routes);
        route.base_url = base_url.clone();
        route.model = normalize_model(input.model);
        route.auth_mode = input.auth_mode;
        (persisted, saved_route)
    };

    if input.auth_mode != settings::ProviderAuthMode::None
        && submitted_api_key.is_none()
        && !matches_saved_connection(&saved_route, &base_url, input.auth_mode)
    {
        return Err("URL 或鉴权方式已变化，请输入新连接的 API Key 后再保存。".to_string());
    }

    let key_change = submitted_api_key
        .as_deref()
        .map(|api_key| replace_route_api_key(route_id, api_key))
        .transpose()?;

    if let Err(error) = state.persist_settings(updated) {
        if let Some(previous) = key_change {
            restore_route_api_key(route_id, previous.as_deref()).map_err(|rollback_error| {
                format!("{error}；同时无法回滚 API Key：{rollback_error}")
            })?;
        }
        return Err(error);
    }

    // 广播路由变更（D-013）：其他窗口（对话设置弹窗等）据此刷新模型显示，
    // 避免保存后别处仍显示旧模型。
    let _ = app.emit(
        "provider-settings-changed",
        serde_json::json!({ "routeId": input.route_id }),
    );
    Ok(get_provider_settings(state))
}

#[tauri::command]
fn get_audio_settings(state: State<'_, std::sync::Arc<ProviderState>>) -> AudioSettingsView {
    let persisted = state.settings.lock().expect("audio settings lock");
    AudioSettingsView {
        microphone_enabled: persisted.audio.microphone_enabled,
        input_device_id: persisted.audio.input_device_id.clone(),
        recognition_language: persisted.audio.recognition_language.clone(),
        tts_enabled: persisted.audio.tts_enabled,
        tts_voice: persisted.audio.tts_voice.clone(),
        tts_engine: persisted.audio.tts_engine,
        local_tts_url: persisted.audio.local_tts_url.clone(),
        persistence_warning: state
            .load_warning
            .lock()
            .expect("provider warning lock")
            .clone(),
    }
}

#[tauri::command]
fn save_audio_settings(
    state: State<'_, std::sync::Arc<ProviderState>>,
    local_tts_runtime: State<'_, local_tts_runtime::LocalTtsRuntime>,
    input: AudioSettingsInput,
) -> Result<AudioSettingsView, String> {
    let input_device_id = normalize_device_id(input.input_device_id)?;
    let recognition_language =
        settings::normalize_recognition_language(&input.recognition_language)?;
    let tts_voice = settings::normalize_tts_voice(&input.tts_voice)?;
    let local_tts_url = settings::normalize_local_tts_url(&input.local_tts_url)?;
    let updated = {
        let persisted = state.settings.lock().expect("audio settings lock");
        let mut persisted = persisted.clone();
        persisted.audio.microphone_enabled = input.microphone_enabled;
        persisted.audio.input_device_id = input_device_id;
        persisted.audio.recognition_language = recognition_language;
        persisted.audio.tts_enabled = input.tts_enabled;
        persisted.audio.tts_voice = tts_voice;
        persisted.audio.tts_engine = input.tts_engine;
        persisted.audio.local_tts_url = local_tts_url.clone();
        persisted
    };
    state.persist_settings(updated)?;
    if input.tts_engine == settings::TtsEngine::LocalCosyVoice {
        let _ = local_tts_runtime.ensure_started(&local_tts_url);
    }
    Ok(get_audio_settings(state))
}

#[tauri::command]
async fn get_local_tts_status(
    state: State<'_, std::sync::Arc<ProviderState>>,
    local_tts_runtime: State<'_, local_tts_runtime::LocalTtsRuntime>,
) -> Result<LocalTtsStatusView, String> {
    let url = state
        .settings
        .lock()
        .expect("audio settings lock")
        .audio
        .local_tts_url
        .clone();
    let health = LocalCosyVoiceAdapter::health(&url).await;
    if !matches!(health, Ok(ref value) if value.ready) {
        match local_tts_runtime.ensure_started(&url) {
            Ok(true) => {
                return Ok(LocalTtsStatusView {
                    ready: false,
                    message: "本地 CosyVoice 正在启动，首次加载模型需要一点时间。".to_string(),
                    device: None,
                    sample_rate: None,
                });
            }
            Ok(false) if url == settings::DEFAULT_LOCAL_TTS_URL => {
                return Ok(LocalTtsStatusView {
                    ready: false,
                    message: "本地 CosyVoice 正在启动，首次加载模型需要一点时间。".to_string(),
                    device: None,
                    sample_rate: None,
                });
            }
            Ok(false) => {}
            Err(error) => {
                return Ok(LocalTtsStatusView {
                    ready: false,
                    message: error,
                    device: None,
                    sample_rate: None,
                });
            }
        }
    }
    Ok(match health {
        Ok(health) if health.ready => LocalTtsStatusView {
            ready: true,
            message: "本地 CosyVoice 已就绪。".to_string(),
            device: health.device,
            sample_rate: health.sample_rate,
        },
        Ok(_) => LocalTtsStatusView {
            ready: false,
            message: "本地 CosyVoice 正在启动。".to_string(),
            device: None,
            sample_rate: None,
        },
        Err(error) => LocalTtsStatusView {
            ready: false,
            message: error.message,
            device: None,
            sample_rate: None,
        },
    })
}

#[tauri::command]
fn get_perception_settings(state: State<'_, std::sync::Arc<ProviderState>>) -> PerceptionSettingsView {
    let persisted = state.settings.lock().expect("perception settings lock");
    PerceptionSettingsView {
        mode: persisted.perception.mode,
        onboarding_completed: persisted.perception.onboarding_completed,
        persistence_warning: state
            .load_warning
            .lock()
            .expect("provider warning lock")
            .clone(),
    }
}

#[tauri::command]
fn save_perception_settings(
    app: tauri::AppHandle,
    state: State<'_, std::sync::Arc<ProviderState>>,
    runtime: State<'_, PerceptionRuntimeState>,
    assist: State<'_, PerceptionAssistState>,
    insight_gate: State<'_, ObservationInsightGateState>,
    input: PerceptionSettingsInput,
) -> Result<PerceptionSettingsView, String> {
    let updated = {
        let persisted = state.settings.lock().expect("perception settings lock");
        let mut persisted = persisted.clone();
        persisted.perception.mode = input.mode;
        persisted.perception.onboarding_completed = input.onboarding_completed;
        persisted
    };
    state.persist_settings(updated)?;
    assist.reset();
    // 观察模式切换会重置洞察门的驻留/去重状态，避免陈旧驻留时长触发立刻开口。
    *insight_gate.0.lock().expect("observation insight gate lock") =
        proactive::ObservationInsightGate::default();
    if input.mode != settings::PerceptionMode::Assist {
        runtime.stop();
    } else {
        runtime.stop();
        spawn_assist_sample(app.clone());
    }
    let view = get_perception_settings(state);
    let _ = app.emit("perception-settings-changed", view.mode);
    let _ = app.emit(
        "perception-runtime-changed",
        current_perception_view(view.mode, &runtime),
    );
    Ok(view)
}

#[tauri::command]
fn get_proactive_settings(state: State<'_, std::sync::Arc<ProviderState>>) -> ProactiveSettingsView {
    let persisted = state.settings.lock().expect("proactive settings lock");
    ProactiveSettingsView {
        enabled: persisted.proactive.enabled,
        quiet_start_hour: persisted.proactive.quiet_start_hour,
        quiet_end_hour: persisted.proactive.quiet_end_hour,
        persistence_warning: state
            .load_warning
            .lock()
            .expect("provider warning lock")
            .clone(),
    }
}

#[tauri::command]
fn save_proactive_settings(
    app: tauri::AppHandle,
    state: State<'_, std::sync::Arc<ProviderState>>,
    runtime: State<'_, ProactiveRuntimeState>,
    input: ProactiveSettingsInput,
) -> Result<ProactiveSettingsView, String> {
    let (quiet_start_hour, quiet_end_hour) =
        settings::normalize_quiet_hours(input.quiet_start_hour, input.quiet_end_hour)?;
    let updated = {
        let persisted = state.settings.lock().expect("proactive settings lock");
        let mut persisted = persisted.clone();
        persisted.proactive.enabled = input.enabled;
        persisted.proactive.quiet_start_hour = quiet_start_hour;
        persisted.proactive.quiet_end_hour = quiet_end_hour;
        persisted
    };
    state.persist_settings(updated)?;
    runtime.0.lock().expect("proactive runtime lock").reset();
    let view = get_proactive_settings(state);
    let _ = app.emit("proactive-settings-changed", view.enabled);
    Ok(view)
}

#[tauri::command]
fn get_agent_permissions(state: State<'_, std::sync::Arc<ProviderState>>) -> AgentPermissionsView {
    let persisted = state.settings.lock().expect("agent permissions lock");
    AgentPermissionsView {
        command_mode: persisted.agent_permissions.command_mode,
        persistence_warning: state
            .load_warning
            .lock()
            .expect("provider warning lock")
            .clone(),
    }
}

#[tauri::command]
fn save_agent_permissions(
    state: State<'_, std::sync::Arc<ProviderState>>,
    input: AgentPermissionsInput,
) -> Result<AgentPermissionsView, String> {
    let updated = {
        let persisted = state.settings.lock().expect("agent permissions lock");
        let mut persisted = persisted.clone();
        persisted.agent_permissions.command_mode = input.command_mode;
        persisted
    };
    state.persist_settings(updated)?;
    Ok(get_agent_permissions(state))
}

#[tauri::command]
fn get_codex_settings(state: State<'_, std::sync::Arc<ProviderState>>) -> CodexSettingsView {
    let persisted = state.settings.lock().expect("codex settings lock");
    CodexSettingsView {
        enabled: persisted.codex.enabled,
        executable: persisted.codex.executable.clone(),
        model: persisted.codex.model.clone(),
        effort: persisted.codex.effort.clone(),
        persistence_warning: state
            .load_warning
            .lock()
            .expect("provider warning lock")
            .clone(),
    }
}

#[tauri::command]
fn save_codex_settings(
    state: State<'_, std::sync::Arc<ProviderState>>,
    codex_manager: State<'_, std::sync::Arc<codex::CodexManager>>,
    input: CodexSettingsInput,
) -> Result<CodexSettingsView, String> {
    let executable = input.executable.filter(|path| !path.trim().is_empty());
    let model = input.model.filter(|model| !model.trim().is_empty());
    let effort = input.effort.filter(|effort| !effort.trim().is_empty());
    let updated = {
        let persisted = state.settings.lock().expect("codex settings lock");
        let mut persisted = persisted.clone();
        persisted.codex.enabled = input.enabled;
        persisted.codex.executable = executable.clone();
        persisted.codex.model = model.clone();
        persisted.codex.effort = effort.clone();
        persisted
    };
    state.persist_settings(updated)?;
    codex_manager.update_config(executable, model, effort);
    Ok(get_codex_settings(state))
}

/// 启动微信 Bot（凭据齐备时）；返回错误文案（不中断调用方）。
fn start_wechat_bot(app: &tauri::AppHandle) -> Result<(), String> {
    let data_dir = app
        .state::<std::sync::Arc<ProviderState>>()
        .data_dir
        .clone()
        .ok_or_else(|| "数据目录不可用。".to_string())?;
    let context = bridge::wechat::WeChatBotContext {
        app: app.clone(),
        data_dir,
        provider: app.state::<std::sync::Arc<ProviderState>>().inner().clone(),
        agent_state: app.state::<std::sync::Arc<agent::AgentState>>().inner().clone(),
        mcp: app.state::<std::sync::Arc<mcp::McpRuntime>>().inner().clone(),
    };
    let (stop, status) = bridge::wechat::start_bot(context)?;
    app.state::<bridge::BridgeManager>().register_wechat(stop, status);
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MinecraftSettingsView {
    enabled: bool,
    node_path: Option<String>,
    bot_name: Option<String>,
    connected: bool,
    persistence_warning: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MinecraftSettingsInput {
    enabled: bool,
    node_path: Option<String>,
    bot_name: Option<String>,
}

#[tauri::command]
fn get_minecraft_settings(
    state: State<'_, std::sync::Arc<ProviderState>>,
    minecraft_manager: State<'_, std::sync::Arc<minecraft::MinecraftManager>>,
) -> MinecraftSettingsView {
    let persisted = state.settings.lock().expect("minecraft settings lock");
    MinecraftSettingsView {
        enabled: persisted.minecraft.enabled,
        node_path: persisted.minecraft.node_path.clone(),
        bot_name: persisted.minecraft.bot_name.clone(),
        connected: minecraft_manager.is_connected(),
        persistence_warning: state
            .load_warning
            .lock()
            .expect("provider warning lock")
            .clone(),
    }
}

#[tauri::command]
fn save_minecraft_settings(
    state: State<'_, std::sync::Arc<ProviderState>>,
    minecraft_manager: State<'_, std::sync::Arc<minecraft::MinecraftManager>>,
    input: MinecraftSettingsInput,
) -> Result<MinecraftSettingsView, String> {
    let node_path = input.node_path.filter(|path| !path.trim().is_empty());
    let bot_name = input.bot_name.filter(|name| !name.trim().is_empty());
    let updated = {
        let persisted = state.settings.lock().expect("minecraft settings lock");
        let mut persisted = persisted.clone();
        persisted.minecraft.enabled = input.enabled;
        persisted.minecraft.node_path = node_path.clone();
        persisted.minecraft.bot_name = bot_name.clone();
        persisted
    };
    state.persist_settings(updated)?;
    minecraft_manager.update_config(node_path, bot_name);
    Ok(get_minecraft_settings(state, minecraft_manager))
}

#[tauri::command]
fn get_wechat_settings(
    state: State<'_, std::sync::Arc<ProviderState>>,
    bridge: State<'_, bridge::BridgeManager>,
) -> WeChatSettingsView {
    let persisted = state.settings.lock().expect("wechat settings lock");
    let has_credentials = state
        .data_dir
        .as_ref()
        .and_then(|dir| bridge::wechat::load_account(dir))
        .map(|account| bridge::wechat::load_token(&account.account_id).is_some())
        .unwrap_or(false);
    WeChatSettingsView {
        enabled: persisted.wechat.enabled,
        owner_user_id: persisted.wechat.owner_user_id.clone(),
        has_credentials,
        online: bridge.is_wechat_online(),
        status: bridge.wechat_status(),
        persistence_warning: state
            .load_warning
            .lock()
            .expect("provider warning lock")
            .clone(),
    }
}

#[tauri::command]
fn save_wechat_settings(
    app: tauri::AppHandle,
    state: State<'_, std::sync::Arc<ProviderState>>,
    bridge: State<'_, bridge::BridgeManager>,
    input: WeChatSettingsInput,
) -> Result<WeChatSettingsView, String> {
    let updated = {
        let persisted = state.settings.lock().expect("wechat settings lock");
        let mut persisted = persisted.clone();
        persisted.wechat.enabled = input.enabled;
        persisted
    };
    state.persist_settings(updated)?;
    if input.enabled {
        if !bridge.is_wechat_online() {
            start_wechat_bot(&app)?;
        }
    } else {
        bridge.stop_wechat();
    }
    Ok(get_wechat_settings(state, bridge))
}

#[tauri::command]
fn wechat_login_start(app: tauri::AppHandle, state: State<'_, std::sync::Arc<ProviderState>>) -> Result<(), String> {
    let data_dir = state
        .data_dir
        .clone()
        .ok_or_else(|| "数据目录不可用。".to_string())?;
    tauri::async_runtime::spawn(async move {
        bridge::wechat::qr_login(app, data_dir).await;
    });
    Ok(())
}

#[tauri::command]
fn wechat_unpair(
    app: tauri::AppHandle,
    state: State<'_, std::sync::Arc<ProviderState>>,
    bridge: State<'_, bridge::BridgeManager>,
) -> Result<WeChatSettingsView, String> {
    bridge.stop_wechat();
    if let Some(dir) = state.data_dir.clone() {
        bridge::wechat::clear_account(&dir);
    }
    let updated = {
        let persisted = state.settings.lock().expect("wechat settings lock");
        let mut persisted = persisted.clone();
        persisted.wechat.enabled = false;
        persisted.wechat.owner_user_id = None;
        persisted
    };
    state.persist_settings(updated)?;
    let _ = app.emit("wechat-status", serde_json::json!({ "status": "offline" }));
    Ok(get_wechat_settings(state, bridge))
}

#[tauri::command]
fn get_action_directory(state: State<'_, std::sync::Arc<ProviderState>>) -> ActionDirectoryView {
    let persisted = state.settings.lock().expect("action directory lock");
    ActionDirectoryView {
        directory: persisted.agent_permissions.default_directory.clone(),
        persistence_warning: state
            .load_warning
            .lock()
            .expect("provider warning lock")
            .clone(),
    }
}

#[tauri::command]
fn save_action_directory(
    state: State<'_, std::sync::Arc<ProviderState>>,
    input: ActionDirectoryInput,
) -> Result<ActionDirectoryView, String> {
    let directory = input
        .directory
        .as_deref()
        .map(str::trim)
        .filter(|directory| !directory.is_empty())
        .map(|directory| {
            let path = PathBuf::from(directory);
            if !path.is_absolute() || !path.is_dir() {
                return Err("默认行动目录必须是存在的绝对文件夹。".to_string());
            }
            Ok(path.display().to_string())
        })
        .transpose()?;
    let updated = {
        let persisted = state.settings.lock().expect("action directory lock");
        let mut persisted = persisted.clone();
        persisted.agent_permissions.default_directory = directory;
        persisted
    };
    state.persist_settings(updated)?;
    Ok(get_action_directory(state))
}

#[tauri::command]
fn get_custom_instructions(state: State<'_, std::sync::Arc<ProviderState>>) -> CustomInstructionsView {
    let persisted = state.settings.lock().expect("custom instructions lock");
    CustomInstructionsView {
        instructions: persisted.custom_instructions.clone(),
        persistence_warning: state
            .load_warning
            .lock()
            .expect("provider warning lock")
            .clone(),
    }
}

#[tauri::command]
fn save_custom_instructions(
    state: State<'_, std::sync::Arc<ProviderState>>,
    input: CustomInstructionsInput,
) -> Result<CustomInstructionsView, String> {
    let instructions = settings::normalize_custom_instructions(&input.instructions)?;
    let updated = {
        let persisted = state.settings.lock().expect("custom instructions lock");
        let mut persisted = persisted.clone();
        persisted.custom_instructions = instructions;
        persisted
    };
    state.persist_settings(updated)?;
    Ok(get_custom_instructions(state))
}

#[tauri::command]
fn poll_proactive_prompt(
    app: tauri::AppHandle,
    settings_state: State<'_, std::sync::Arc<ProviderState>>,
    runtime: State<'_, ProactiveRuntimeState>,
    click_through: State<'_, ClickThroughState>,
) -> Result<Option<proactive::ProactivePrompt>, String> {
    let settings = settings_state
        .settings
        .lock()
        .expect("proactive settings lock")
        .proactive
        .clone();
    let window_visible = app
        .get_webview_window("main")
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false);
    Ok(runtime.0.lock().expect("proactive runtime lock").poll(
        &settings,
        unix_time_ms(),
        local_hour(),
        window_visible && !click_through.is_enabled(),
    ))
}

#[tauri::command]
fn respond_to_proactive_prompt(
    runtime: State<'_, ProactiveRuntimeState>,
    prompt_id: String,
    feedback: ProactiveFeedbackInput,
) -> Result<bool, String> {
    let prompt_id = prompt_id.trim();
    if prompt_id.is_empty() || prompt_id.len() > 80 {
        return Err("主动提醒标识无效。".to_string());
    }
    Ok(runtime.0.lock().expect("proactive runtime lock").respond(
        prompt_id,
        feedback.into(),
        unix_time_ms(),
    ))
}

/// P8-002：详细聊天窗口取出「去聊天」待注入的观察摘要（一次性，取出即清空）。
#[tauri::command]
fn take_pending_observation_context(
    runtime: State<'_, ProactiveRuntimeState>,
) -> Result<Option<String>, String> {
    Ok(runtime
        .0
        .lock()
        .expect("proactive runtime lock")
        .take_pending_chat_context())
}

fn perception_runtime_view(
    mode: settings::PerceptionMode,
    phase: PerceptionRuntimePhase,
    source: Option<PerceptionSessionSource>,
    snapshot: Option<perception::ObservationSnapshot>,
    understanding: Option<VisionUnderstandingView>,
    vision_error: Option<String>,
) -> PerceptionRuntimeView {
    let status = match (mode, phase) {
        (settings::PerceptionMode::Off, _) => PerceptionRuntimeStatus::Disabled,
        (settings::PerceptionMode::OnDemand, PerceptionRuntimePhase::Idle) => {
            PerceptionRuntimeStatus::Idle
        }
        (settings::PerceptionMode::Assist, PerceptionRuntimePhase::Idle) => {
            PerceptionRuntimeStatus::AssistIdle
        }
        (_, PerceptionRuntimePhase::LocalObservation)
            if source == Some(PerceptionSessionSource::Assist) =>
        {
            PerceptionRuntimeStatus::AssistObservation
        }
        (_, PerceptionRuntimePhase::VisualUnderstanding)
            if source == Some(PerceptionSessionSource::Assist) =>
        {
            PerceptionRuntimeStatus::AssistUnderstanding
        }
        (_, PerceptionRuntimePhase::LocalObservation) => PerceptionRuntimeStatus::LocalObservation,
        (_, PerceptionRuntimePhase::VisualUnderstanding) => {
            PerceptionRuntimeStatus::VisualUnderstanding
        }
    };
    let completed_manual_observation = source == Some(PerceptionSessionSource::Manual)
        && status == PerceptionRuntimeStatus::Idle;
    let session_visible = completed_manual_observation
        || matches!(
            status,
            PerceptionRuntimeStatus::AssistIdle
                | PerceptionRuntimeStatus::LocalObservation
                | PerceptionRuntimeStatus::VisualUnderstanding
                | PerceptionRuntimeStatus::AssistObservation
                | PerceptionRuntimeStatus::AssistUnderstanding
        );
    PerceptionRuntimeView {
        snapshot: session_visible.then_some(snapshot).flatten(),
        understanding: session_visible.then_some(understanding).flatten(),
        vision_error: session_visible.then_some(vision_error).flatten(),
        status,
    }
}

fn current_perception_view(
    mode: settings::PerceptionMode,
    runtime: &PerceptionRuntimeState,
) -> PerceptionRuntimeView {
    let (phase, source, snapshot, understanding, vision_error) = runtime.view_data();
    perception_runtime_view(mode, phase, source, snapshot, understanding, vision_error)
}

fn current_perception_view_for_state(
    settings_state: &ProviderState,
    runtime: &PerceptionRuntimeState,
) -> PerceptionRuntimeView {
    let mode = settings_state
        .settings
        .lock()
        .expect("perception settings lock")
        .perception
        .mode;
    current_perception_view(mode, runtime)
}

fn emit_perception_runtime(
    app: &tauri::AppHandle,
    settings_state: &ProviderState,
    runtime: &PerceptionRuntimeState,
) -> PerceptionRuntimeView {
    let view = current_perception_view_for_state(settings_state, runtime);
    let _ = app.emit("perception-runtime-changed", view.clone());
    view
}

#[tauri::command]
fn get_perception_runtime(
    settings_state: State<'_, std::sync::Arc<ProviderState>>,
    runtime: State<'_, PerceptionRuntimeState>,
) -> PerceptionRuntimeView {
    current_perception_view_for_state(&settings_state, &runtime)
}

#[derive(Clone, Copy)]
enum PerceptionInvocation {
    Manual,
    Assist(u64),
}

impl PerceptionInvocation {
    fn source(self) -> PerceptionSessionSource {
        match self {
            Self::Manual => PerceptionSessionSource::Manual,
            Self::Assist(_) => PerceptionSessionSource::Assist,
        }
    }
}

#[tauri::command]
async fn start_perception_session(
    app: tauri::AppHandle,
    settings_state: State<'_, std::sync::Arc<ProviderState>>,
    storage_state: State<'_, StorageState>,
    runtime: State<'_, PerceptionRuntimeState>,
    assist: State<'_, PerceptionAssistState>,
) -> Result<PerceptionRuntimeView, String> {
    run_perception_session(
        &app,
        &settings_state,
        &storage_state,
        &runtime,
        &assist,
        PerceptionInvocation::Manual,
    )
    .await
}

async fn run_perception_session(
    app: &tauri::AppHandle,
    settings_state: &ProviderState,
    storage_state: &StorageState,
    runtime: &PerceptionRuntimeState,
    assist: &PerceptionAssistState,
    invocation: PerceptionInvocation,
) -> Result<PerceptionRuntimeView, String> {
    let (mode, vision_route) = {
        let settings = settings_state
            .settings
            .lock()
            .expect("perception settings lock");
        (
            settings.perception.mode,
            settings.model_routes.vision.clone(),
        )
    };
    match invocation {
        PerceptionInvocation::Manual if mode == settings::PerceptionMode::Off => {
            return Err("屏幕感知已关闭，请先在设置中选择“按需”或“低频辅助”。".to_string());
        }
        PerceptionInvocation::Assist(generation)
            if mode != settings::PerceptionMode::Assist || !assist.is_active(generation) =>
        {
            return Ok(current_perception_view_for_state(settings_state, runtime));
        }
        _ => {}
    }

    let vision_config = (|| -> Result<VisionExecutionConfig, String> {
        let storage = match &storage_state.0 {
            Ok(storage) => Arc::clone(storage),
            Err(error) => return Err(format!("调用记录服务不可用：{error}")),
        };
        let model = vision_route
            .model
            .clone()
            .ok_or_else(|| "尚未选择视觉模型。".to_string())?;
        let api_key = route_api_key(ModelRouteId::Vision, &vision_route)?.0;
        Ok(VisionExecutionConfig {
            base_url: vision_route.base_url.clone(),
            model,
            auth_mode: vision_route.auth_mode,
            api_key,
            recorder: storage,
        })
    })()
    .ok();

    let session_id = runtime.begin(invocation.source())?;
    let pending = current_perception_view(mode, &runtime);
    let _ = app.emit("perception-runtime-changed", pending);

    let provider_connected = vision_config.is_some();
    let capture = match tauri::async_runtime::spawn_blocking(move || {
        perception::capture_foreground_window(provider_connected)
    })
    .await
    {
        Ok(capture) => capture,
        Err(error) => {
            runtime.stop_session(session_id);
            emit_perception_runtime(app, settings_state, runtime);
            return Err(format!("窗口观察任务异常退出：{error}"));
        }
    };
    let capture = match capture {
        Ok(capture) => capture,
        Err(error) => {
            runtime.stop_session(session_id);
            emit_perception_runtime(app, settings_state, runtime);
            return Err(error);
        }
    };
    if let PerceptionInvocation::Assist(generation) = invocation {
        if !assist.is_active(generation) {
            runtime.stop_session(session_id);
            return Ok(emit_perception_runtime(app, settings_state, runtime));
        }
    }
    let signature = capture.signature;
    let observed_scene = capture.snapshot.safety.scene;
    if !runtime.set_snapshot(session_id, capture.snapshot) {
        return Ok(current_perception_view_for_state(settings_state, runtime));
    }
    let view = current_perception_view_for_state(settings_state, runtime);
    let _ = app.emit("perception-runtime-changed", view.clone());

    if let PerceptionInvocation::Assist(generation) = invocation {
        match assist.record_sample(generation, signature) {
            None => {
                runtime.stop_session(session_id);
                return Ok(emit_perception_runtime(app, settings_state, runtime));
            }
            Some(false) => {
                runtime.finish_assist(session_id);
                return Ok(emit_perception_runtime(app, settings_state, runtime));
            }
            Some(true) => {}
        }
    }

    let (Some(config), Some(jpeg)) = (vision_config, capture.sanitized_jpeg) else {
        if matches!(invocation, PerceptionInvocation::Assist(_)) {
            runtime.finish_assist(session_id);
            return Ok(emit_perception_runtime(app, settings_state, runtime));
        }
        runtime.finish_manual(session_id);
        return Ok(emit_perception_runtime(app, settings_state, runtime));
    };
    if let PerceptionInvocation::Assist(generation) = invocation {
        if !assist.reserve_provider_call(generation, unix_time_ms()) {
            runtime.finish_assist(session_id);
            return Ok(emit_perception_runtime(app, settings_state, runtime));
        }
    }
    let cancellation = StreamCancellation::default();
    if !runtime.begin_visual(session_id, cancellation.clone()) {
        return Ok(current_perception_view_for_state(settings_state, runtime));
    }
    emit_perception_runtime(app, settings_state, runtime);
    let adapter = match OpenAiVisionAdapter::new(
        &config.base_url,
        config.auth_mode,
        config.api_key,
        config.recorder,
    ) {
        Ok(adapter) => adapter,
        Err(error) => {
            runtime.fail_visual(session_id, error.message);
            if matches!(invocation, PerceptionInvocation::Assist(_)) {
                runtime.finish_assist(session_id);
            } else {
                runtime.finish_manual(session_id);
            }
            return Ok(emit_perception_runtime(app, settings_state, runtime));
        }
    };
    let model = config.model;
    match adapter
        .understand(
            VisionRequest {
                model: model.clone(),
                jpeg,
            },
            cancellation,
        )
        .await
    {
        Ok(result) => {
            let insight_summary = matches!(invocation, PerceptionInvocation::Assist(_))
                .then(|| result.content.clone());
            runtime.finish_visual(
                session_id,
                VisionUnderstandingView {
                    content: result.content,
                    model,
                    completed_at_ms: unix_time_ms(),
                    latency_ms: result.latency.as_millis().min(u128::from(u64::MAX)) as u64,
                },
            );
            if let Some(summary) = insight_summary {
                maybe_offer_observation_insight(app, observed_scene, signature.window_id, &summary);
            }
        }
        Err(error) => {
            runtime.fail_visual(session_id, error.message);
        }
    }
    if matches!(invocation, PerceptionInvocation::Assist(_)) {
        runtime.finish_assist(session_id);
    } else {
        runtime.finish_manual(session_id);
    }
    Ok(emit_perception_runtime(app, settings_state, runtime))
}

async fn run_assist_sample(app: tauri::AppHandle) {
    let generation = {
        let assist = app.state::<PerceptionAssistState>();
        assist.begin_sample()
    };
    let Some(generation) = generation else {
        return;
    };

    let result = {
        let settings_state = app.state::<std::sync::Arc<ProviderState>>();
        let storage_state = app.state::<StorageState>();
        let runtime = app.state::<PerceptionRuntimeState>();
        let assist = app.state::<PerceptionAssistState>();
        run_perception_session(
            &app,
            &settings_state,
            &storage_state,
            &runtime,
            &assist,
            PerceptionInvocation::Assist(generation),
        )
        .await
    };
    app.state::<PerceptionAssistState>()
        .finish_sample(generation);
    if let Err(error) = result {
        eprintln!("low-frequency perception sample failed: {error}");
    }
}

fn spawn_assist_sample(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(run_assist_sample(app));
}

fn spawn_assist_scheduler(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            run_assist_sample(app.clone()).await;
            tokio::time::sleep(ASSIST_CAPTURE_INTERVAL).await;
        }
    });
}

/// P8-001 主动观察交流：辅助摘要先过本地启发式门（场景/驻留/去重/并发），
/// 通过后才调用一次 LLM 开口判断；判断说开口才把文案投入治理门排队。
/// 任何一步失败都只记录诊断日志，绝不影响观察主链路。
fn maybe_offer_observation_insight(
    app: &tauri::AppHandle,
    scene: perception::SensitiveScene,
    window_id: u64,
    summary: &str,
) {
    let gate = app.state::<ObservationInsightGateState>();
    let candidate = {
        gate.0
            .lock()
            .expect("observation insight gate lock")
            .evaluate(
                scene == perception::SensitiveScene::Standard,
                window_id,
                summary,
                unix_time_ms(),
            )
    };
    let Ok(candidate) = candidate else {
        return;
    };
    let provider_state = app.state::<std::sync::Arc<ProviderState>>();
    let storage_state = app.state::<StorageState>();
    let (Some(config), Ok(storage)) = (
        memory_extraction_config(&provider_state),
        memory_storage(&storage_state),
    ) else {
        gate.0
            .lock()
            .expect("observation insight gate lock")
            .complete_judge();
        return;
    };
    let app_handle = app.clone();
    let summary = summary.to_string();
    tauri::async_runtime::spawn(async move {
        let judged = run_insight_judge(&config, storage, &summary, candidate.dwell_ms).await;
        app_handle
            .state::<ObservationInsightGateState>()
            .0
            .lock()
            .expect("observation insight gate lock")
            .complete_judge();
        match judged {
            Ok(Some(message)) => {
                let offered = app_handle
                    .state::<ProactiveRuntimeState>()
                    .0
                    .lock()
                    .expect("proactive runtime lock")
                    .offer_insight(message, summary);
                memory_bridge::diag_log(&format!("observation insight offered={offered}"));
            }
            Ok(None) => memory_bridge::diag_log("observation insight judge chose silence"),
            Err(error) => {
                memory_bridge::diag_log(&format!("observation insight judge failed: {error}"));
            }
        }
    });
}

async fn run_insight_judge(
    config: &memory_bridge::MemoryExtractionConfig,
    storage: Arc<storage::Storage>,
    summary: &str,
    dwell_ms: u64,
) -> Result<Option<String>, String> {
    let recorder: Arc<dyn CallRecorder> = storage;
    let adapter = OpenAiChatAdapter::new_with_capability(
        &config.base_url,
        config.auth_mode,
        config.api_key.clone(),
        recorder,
        "proactive.observation_insight",
    )
    .map_err(|error| format!("无法初始化观察洞察适配器：{error}"))?;
    let mut request = ChatRequest::new(
        config.model.clone(),
        proactive::insight_judge_messages(summary, dwell_ms),
        INSIGHT_JUDGE_MAX_TOKENS,
    );
    request.temperature = Some(0.0);

    let mut response = String::new();
    adapter
        .stream_chat(request, StreamCancellation::default(), |event| {
            let ChatStreamEvent::ContentDelta(delta) = event;
            response.push_str(&delta);
            Ok(())
        })
        .await
        .map_err(|error| format!("观察洞察判断请求失败：{error}"))?;
    Ok(proactive::parse_insight_judge_response(&response))
}

#[tauri::command]
fn stop_perception_session(
    app: tauri::AppHandle,
    settings_state: State<'_, std::sync::Arc<ProviderState>>,
    runtime: State<'_, PerceptionRuntimeState>,
) -> Result<PerceptionRuntimeView, String> {
    runtime.stop();
    let view = get_perception_runtime(settings_state, runtime);
    let _ = app.emit("perception-runtime-changed", view.clone());
    Ok(view)
}

fn apply_blocking_auth(
    request: reqwest::blocking::RequestBuilder,
    auth_mode: settings::ProviderAuthMode,
    api_key: Option<&str>,
) -> Result<reqwest::blocking::RequestBuilder, String> {
    match auth_mode {
        settings::ProviderAuthMode::None => Ok(request),
        settings::ProviderAuthMode::ApiKey => api_key
            .filter(|api_key| !api_key.trim().is_empty())
            .map(|api_key| request.header("api-key", api_key))
            .ok_or_else(|| "读取模型前请先输入或保存 API Key。".to_string()),
        settings::ProviderAuthMode::Bearer => api_key
            .filter(|api_key| !api_key.trim().is_empty())
            .map(|api_key| request.bearer_auth(api_key))
            .ok_or_else(|| "读取模型前请先输入或保存 API Key。".to_string()),
    }
}

#[tauri::command]
fn list_provider_models(
    state: State<'_, std::sync::Arc<ProviderState>>,
    input: ModelListInput,
) -> Result<Vec<ProviderModel>, String> {
    let route_id = ModelRouteId::parse(&input.route_id)?;
    let base_url = normalize_base_url(&input.base_url)?;
    let saved_route = state
        .settings
        .lock()
        .expect("provider settings lock")
        .model_routes
        .clone();
    let saved_route = route_id.route(&saved_route);
    let api_key = api_key_for_model_list(
        route_id,
        saved_route,
        &base_url,
        input.auth_mode,
        normalize_submitted_api_key(input.api_key.as_deref()),
    )?;
    fetch_provider_models(&base_url, input.auth_mode, api_key.as_deref())
}

fn fetch_provider_models(
    base_url: &str,
    auth_mode: settings::ProviderAuthMode,
    api_key: Option<&str>,
) -> Result<Vec<ProviderModel>, String> {
    let response = apply_blocking_auth(
        reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(12))
            .build()
            .map_err(|error| format!("无法创建模型列表请求：{error}"))?
            .get(format!("{base_url}/models")),
        auth_mode,
        api_key,
    )?
    .send()
    .map_err(|error| format!("模型列表请求失败：{error}"))?
    .error_for_status()
    .map_err(|error| format!("模型列表请求被拒绝：{error}"))?
    .json::<ModelListResponse>()
    .map_err(|error| format!("模型列表响应无法解析：{error}"))?;

    Ok(response
        .data
        .into_iter()
        .map(|model| ProviderModel {
            id: model.id,
            owned_by: model.owned_by,
        })
        .collect())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CondenseSpeechInput {
    text: String,
}

#[tauri::command]
async fn condense_speech_text(
    provider_state: State<'_, std::sync::Arc<ProviderState>>,
    storage_state: State<'_, StorageState>,
    input: CondenseSpeechInput,
) -> Result<String, String> {
    let text = input.text.trim();
    if text.is_empty() {
        return Err("没有可精炼的播报内容。".to_string());
    }
    let Some(config) = memory_extraction_config(&provider_state) else {
        return Err("播报精炼模型未配置。".to_string());
    };
    let storage = storage_state.0.as_ref().map_err(Clone::clone)?.clone();
    let recorder: Arc<dyn CallRecorder> = storage;
    let adapter = OpenAiChatAdapter::new_with_capability(
        &config.base_url,
        config.auth_mode,
        config.api_key,
        recorder,
        "speech.condense",
    )
    .map_err(|error| format!("无法初始化播报精炼适配器：{error}"))?;
    let prompt = format!(
        "你是语音播报精炼助手。把下面这段 AI 助手回复压缩成口语化语音播报：\n\
        - 一两句话，不超过 80 个汉字。\n\
        - 保留关键结论、完成状态、数字、文件路径或失败原因，其余省略。\n\
        - 去掉 Markdown 标记、代码内容、URL 和表格。\n\
        - 以「老师，」开头，语气自然亲切。\n\
        - 只输出播报文本，不要任何解释。\n\n\
        回复原文：\n{}",
        text.chars().take(3_000).collect::<String>(),
    );
    let mut request = ChatRequest::new(
        config.model,
        vec![provider::chat::ChatMessage::new(
            provider::chat::ChatRole::User,
            prompt,
        )],
        // 推理模型 reasoning 消耗不确定，给足空间避免 content 截断为空。
        512,
    );
    request.temperature = Some(0.3);
    let mut response = String::new();
    adapter
        .stream_chat(request, StreamCancellation::default(), |event| {
            let ChatStreamEvent::ContentDelta(delta) = event;
            response.push_str(&delta);
            Ok(())
        })
        .await
        .map_err(|error| format!("播报精炼请求失败：{error}"))?;
    let condensed = response
        .trim()
        .trim_matches(['"', '“', '”', '「', '」'])
        .trim();
    if condensed.is_empty() {
        return Err("播报精炼没有返回可用内容。".to_string());
    }
    Ok(condensed.chars().take(300).collect())
}

#[tauri::command]
async fn transcribe_ptt(
    model_state: State<'_, local_model::LocalModelState>,
    settings_state: State<'_, std::sync::Arc<ProviderState>>,
    input: local_model::PttTranscriptionInput,
) -> Result<local_model::PttTranscription, String> {
    local_model::validate_ptt_input(&input)?;
    let recognition_language = settings_state
        .settings
        .lock()
        .expect("audio settings lock")
        .audio
        .recognition_language
        .clone();
    let _lease = model_state.begin_transcription()?;
    tauri::async_runtime::spawn_blocking(move || {
        local_model::transcribe_ptt(input, &recognition_language)
    })
    .await
    .map_err(|error| format!("本地语音 Worker 任务异常退出：{error}"))?
}

#[tauri::command]
async fn synthesize_tts(
    provider_state: State<'_, std::sync::Arc<ProviderState>>,
    storage_state: State<'_, StorageState>,
    tts_state: State<'_, TtsSynthesisState>,
    local_tts_runtime: State<'_, local_tts_runtime::LocalTtsRuntime>,
    input: TtsSynthesisInput,
) -> Result<TtsSynthesisOutput, String> {
    let request_id = input.request_id.trim();
    if request_id.is_empty() || request_id.len() > 128 {
        return Err("TTS 请求标识无效，请重试。".to_string());
    }

    let (tts_route, voice, engine, local_tts_url) = {
        let persisted = provider_state.settings.lock().expect("audio settings lock");
        if !persisted.audio.tts_enabled {
            return Err("播放回复已关闭，请先在阿洛娜的房间中启用。".to_string());
        }
        (
            persisted.model_routes.tts.clone(),
            persisted.audio.tts_voice.clone(),
            persisted.audio.tts_engine,
            persisted.audio.local_tts_url.clone(),
        )
    };
    let storage = match &storage_state.0 {
        Ok(storage) => Arc::clone(storage),
        Err(error) => return Err(format!("Provider 调用记录服务不可用：{error}")),
    };
    let recorder: Arc<dyn CallRecorder> = storage;
    // RAII 守卫：以下任意 `?` 早退都会在 drop 时释放单飞槽位（D-001）。
    let (_slot, cancellation) = tts_state.begin(request_id)?;
    let result = match engine {
        settings::TtsEngine::Mimo => {
            let model = tts_route
                .model
                .clone()
                .ok_or_else(|| "尚未选择 TTS 模型，请在阿洛娜的房间 → 模型与服务中保存。".to_string())?;
            let api_key = route_api_key(ModelRouteId::Tts, &tts_route)?.0;
            let adapter = MimoTtsAdapter::new(
                &tts_route.base_url,
                tts_route.auth_mode,
                api_key,
                recorder,
            )
            .map_err(|error| error.message)?;
            adapter
                .synthesize(TtsRequest::new(model, input.text, voice), cancellation)
                .await
        }
        settings::TtsEngine::LocalCosyVoice => {
            ensure_local_tts_ready(&local_tts_runtime, &local_tts_url).await?;
            let adapter = LocalCosyVoiceAdapter::new(&local_tts_url, recorder)
                .map_err(|error| error.message)?;
            adapter
                .synthesize(TtsRequest::new("local-cosyvoice", input.text, "local"), cancellation)
                .await
        }
    };

    result
        .map(|result| TtsSynthesisOutput {
            request_id: request_id.to_string(),
            audio_base64: result.audio_base64,
            latency_ms: result.latency.as_millis().min(u128::from(u64::MAX)) as u64,
        })
        .map_err(|error| error.message)
}

async fn ensure_local_tts_ready(
    runtime: &local_tts_runtime::LocalTtsRuntime,
    url: &str,
) -> Result<(), String> {
    match LocalCosyVoiceAdapter::health(url).await {
        Ok(health) if health.ready => return Ok(()),
        Ok(_) | Err(_) => {}
    }
    runtime.ensure_started(url)?;
    for _ in 0..45 {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        if matches!(LocalCosyVoiceAdapter::health(url).await, Ok(health) if health.ready) {
            return Ok(());
        }
    }
    Err("本地 CosyVoice 启动超时；请检查 GPU、模型，以及项目 voice 目录下的 serve.py 是否可运行。".to_string())
}

#[tauri::command]
fn cancel_tts_synthesis(
    state: State<'_, TtsSynthesisState>,
    request_id: String,
) -> Result<bool, String> {
    let request_id = request_id.trim();
    if request_id.is_empty() {
        return Err("TTS 请求标识无效。".to_string());
    }
    Ok(state.cancel(request_id))
}

fn apply_click_through(
    window: &WebviewWindow,
    state: &ClickThroughState,
    enabled: bool,
) -> Result<bool, String> {
    window
        .set_ignore_cursor_events(enabled)
        .map_err(|error| error.to_string())?;
    state.set_enabled(enabled);
    window
        .emit("click-through-changed", enabled)
        .map_err(|error| error.to_string())?;

    Ok(enabled)
}

#[tauri::command]
fn get_click_through(state: State<'_, ClickThroughState>) -> bool {
    state.is_enabled()
}

#[tauri::command]
fn set_click_through(
    app: tauri::AppHandle,
    state: State<'_, ClickThroughState>,
    enabled: bool,
) -> Result<bool, String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "找不到桌宠主窗口。".to_string())?;
    apply_click_through(&window, &state, enabled)
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn recover_window_position(window: &WebviewWindow) -> Result<(), String> {
    const OFFSCREEN_COORDINATE: i32 = 10_000;
    let position = window.outer_position().map_err(|error| error.to_string())?;
    if position.x.abs() >= OFFSCREEN_COORDINATE || position.y.abs() >= OFFSCREEN_COORDINATE {
        window
            .set_position(PhysicalPosition::new(120, 80))
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn show_settings_window(app: &tauri::AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("settings") {
        window.show().map_err(|error| error.to_string())?;
        recover_window_position(&window)?;
        window.set_focus().map_err(|error| error.to_string())?;
        return Ok(());
    }

    let window = WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("index.html".into()))
        .title("阿洛娜的房间 · 设置")
        .inner_size(920.0, 660.0)
        .min_inner_size(760.0, 560.0)
        .resizable(true)
        .always_on_top(true)
        .center()
        .build()
        .map_err(|error| format!("无法打开设置窗口：{error}"))?;
    recover_window_position(&window)
}

#[tauri::command]
async fn open_settings_window(app: tauri::AppHandle) -> Result<(), String> {
    show_settings_window(&app)
}

fn show_chat_window(app: &tauri::AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("chat") {
        window.show().map_err(|error| error.to_string())?;
        recover_window_position(&window)?;
        window.set_focus().map_err(|error| error.to_string())?;
        return Ok(());
    }

    let window = WebviewWindowBuilder::new(app, "chat", WebviewUrl::App("index.html".into()))
        .title("阿洛娜 · 对话")
        .inner_size(960.0, 680.0)
        .min_inner_size(760.0, 560.0)
        .resizable(true)
        .center()
        .build()
        .map_err(|error| format!("无法打开详细聊天窗口：{error}"))?;
    recover_window_position(&window)
}

#[tauri::command]
async fn open_chat_window(app: tauri::AppHandle) -> Result<(), String> {
    show_chat_window(&app)
}

#[tauri::command]
fn get_active_hermes_conversation(
    state: State<'_, HermesConversationSelection>,
) -> HermesConversationSnapshot {
    state
        .0
        .lock()
        .expect("Hermes conversation selection lock")
        .clone()
}

#[tauri::command]
fn select_active_hermes_conversation(
    app: tauri::AppHandle,
    state: State<'_, HermesConversationSelection>,
    conversation_id: String,
    is_streaming: bool,
) -> Result<(), String> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Err("Hermes 会话标识不能为空。".to_string());
    }
    let snapshot = HermesConversationSnapshot {
        conversation_id: Some(conversation_id.to_string()),
        is_streaming,
    };
    *state
        .0
        .lock()
        .expect("Hermes conversation selection lock") = snapshot.clone();
    let _ = app.emit("hermes-conversation-selected", snapshot);
    Ok(())
}

#[tauri::command]
fn select_agent_workspace_folder() -> Result<Option<String>, String> {
    pick_folder_dialog()
}

/// 通用文件夹选择器（windows-rs IFileOpenDialog，FOS_PICKFOLDERS）。
fn pick_folder_dialog() -> Result<Option<String>, String> {
    std::thread::spawn(|| unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|error| format!("无法初始化文件夹选择器：{error}"))?;

        let result = (|| {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
                    .map_err(|error| format!("无法创建文件夹选择器：{error}"))?;
            dialog
                .SetOptions(
                    dialog
                        .GetOptions()
                        .map_err(|error| format!("无法配置文件夹选择器：{error}"))?
                        | FOS_PICKFOLDERS,
                )
                .map_err(|error| format!("无法配置文件夹选择器：{error}"))?;

            match dialog.Show(None) {
                Ok(()) => {
                    let selected = dialog
                        .GetResult()
                        .and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH))
                        .map_err(|error| format!("无法读取所选文件夹：{error}"))?;
                    let path = selected.to_string();
                    CoTaskMemFree(Some(selected.0 as *const std::ffi::c_void));
                    path.map(Some)
                        .map_err(|error| format!("所选文件夹路径无效：{error}"))
                }
                Err(error) if error.code().0 == 0x8007_04C7u32 as i32 => Ok(None),
                Err(error) => Err(format!("文件夹选择器异常关闭：{error}")),
            }
        })();

        CoUninitialize();
        result
    })
    .join()
    .map_err(|_| "文件夹选择器线程意外结束。".to_string())?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {    memory_bridge::diag_log("app startup: diag channel alive");
    let shortcut_plugin = tauri_plugin_global_shortcut::Builder::new()
        .with_shortcut(CLICK_THROUGH_SHORTCUT)
        .expect("failed to register click-through recovery shortcut")
        .with_handler(|app, shortcut, event| {
            if event.state != ShortcutState::Pressed
                || !shortcut.matches(Modifiers::CONTROL | Modifiers::SHIFT, Code::KeyY)
            {
                return;
            }

            let state = app.state::<ClickThroughState>();
            let Some(window) = app.get_webview_window("main") else {
                return;
            };

            if let Err(error) = apply_click_through(&window, &state, !state.is_enabled()) {
                eprintln!("failed to toggle click-through from shortcut: {error}");
            }
        })
        .build();

    tauri::Builder::default()
        .manage(ClickThroughState::default())
        .manage(PerceptionRuntimeState::default())
        .manage(PerceptionAssistState::default())
        .manage(ProactiveRuntimeState::default())
        .manage(ExpressionState::default())
        .manage(ObservationInsightGateState::default())
        .manage(std::sync::Arc::new(ProviderState::initialize()))
        .manage(bridge::BridgeManager::new())
        .manage(StorageState(
            storage::default_data_dir()
                .and_then(|dir| storage::Storage::open_in_dir(&dir))
                .map(Arc::new),
        ))
        .manage(HermesConversationSelection::default())
        .manage(TtsSynthesisState::default())
        .manage(local_tts_runtime::LocalTtsRuntime::default())
        .manage(local_model::LocalModelState::default())
        .manage(std::sync::Arc::new(agent::AgentState::default()))
        .manage(std::sync::Arc::new(mcp::McpRuntime::new()))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::POSITION | StateFlags::SIZE)
                .build(),
        )
        .plugin(shortcut_plugin)
        .setup(|app| {
            // Codex 外部编码 Agent 管理器（懒启动 app-server 子进程；存储不可用时降级为仅内存跟踪）。
            {
                let storage = app
                    .state::<StorageState>()
                    .0
                    .as_ref()
                    .ok()
                    .cloned();
                let codex_settings = app
                    .state::<std::sync::Arc<ProviderState>>()
                    .settings
                    .lock()
                    .expect("provider settings lock")
                    .codex
                    .clone();
                // AG-007：Codex 结果独立评审复用 Agent 推理路由；路由未配置则评审静默跳过。
                let codex_review = {
                    let provider_state = app.state::<std::sync::Arc<ProviderState>>();
                    let settings = provider_state.settings.lock().expect("provider settings lock");
                    let route = settings.model_routes.code.clone();
                    if route.base_url.trim().is_empty() {
                        None
                    } else {
                        route.model.clone().and_then(|model| {
                            route_api_key(ModelRouteId::Code, &route)
                                .ok()
                                .map(|(key, _)| codex::ReviewConfig {
                                    base_url: route.base_url.clone(),
                                    auth_mode: route.auth_mode,
                                    api_key: key,
                                    model,
                                })
                        })
                    }
                };
                app.manage(std::sync::Arc::new(codex::CodexManager::new(
                    app.handle().clone(),
                    storage,
                    codex_settings.executable,
                    codex_settings.model,
                    codex_settings.effort,
                    codex_review,
                )));
            }
            // panic 观测：默认钩子只打 stderr（dev 控制台易被链接噪音淹没），
            // 这里同步落盘诊断日志，崩溃后可从 memory-extraction.log 定位。
            {
                let default_hook = std::panic::take_hook();
                std::panic::set_hook(Box::new(move |info| {
                    crate::memory_bridge::diag_log(&format!("[panic] {info}"));
                    default_hook(info);
                }));
            }
            // 微信通道：启用且有凭据时启动即上线。
            {
                let enabled = app
                    .state::<std::sync::Arc<ProviderState>>()
                    .settings
                    .lock()
                    .expect("provider settings lock")
                    .wechat
                    .enabled;
                if enabled {
                    if let Err(error) = start_wechat_bot(app.handle()) {
                        crate::memory_bridge::diag_log(&format!("[wechat] auto-start failed: {error}"));
                    }
                }
            }
            // Minecraft 化身管理器（懒启动 Node sidecar；首次 minecraft_companion 调用时 spawn）。
            {
                let minecraft_settings = app
                    .state::<std::sync::Arc<ProviderState>>()
                    .settings
                    .lock()
                    .expect("provider settings lock")
                    .minecraft
                    .clone();
                app.manage(std::sync::Arc::new(minecraft::MinecraftManager::new(
                    app.handle().clone(),
                    app.state::<std::sync::Arc<ProviderState>>().inner().clone(),
                    app.state::<std::sync::Arc<agent::AgentState>>().inner().clone(),
                    app.state::<std::sync::Arc<mcp::McpRuntime>>().inner().clone(),
                    minecraft_settings.node_path,
                    minecraft_settings.bot_name,
                )));
            }
            let show_item = MenuItem::with_id(app, "show", "显示桌宠", true, None::<&str>)?;
            let settings_item = MenuItem::with_id(app, "settings", "打开设置", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "退出 You AI", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &settings_item, &quit_item])?;
            let icon = app
                .default_window_icon()
                .cloned()
                .ok_or("缺少应用图标，无法创建系统托盘。")?;

            TrayIconBuilder::with_id("you-ai-tray")
                .icon(icon)
                .tooltip("You AI")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => show_main_window(app),
                    "settings" => {
                        let app = app.clone();
                        std::thread::spawn(move || {
                            if let Err(error) = show_settings_window(&app) {
                                eprintln!("failed to open settings window: {error}");
                            }
                        });
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;
            let provider = app.state::<std::sync::Arc<ProviderState>>();
            let local_tts_runtime = app.state::<local_tts_runtime::LocalTtsRuntime>();
            let audio = provider.settings.lock().expect("audio settings lock").audio.clone();
            if audio.tts_engine == settings::TtsEngine::LocalCosyVoice {
                let _ = local_tts_runtime.ensure_started(&audio.local_tts_url);
            }
            spawn_assist_scheduler(app.handle().clone());
            cron_delivery::spawn_cron_delivery(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_memories,
            get_usage_stats,
            cron_list_jobs,
            cron_create_job,
            cron_set_enabled,
            cron_delete_job,
            skill_list,
            skill_set_enabled,
            skill_import,
            skill_delete,
            skill_choose_folder,
            get_tavily_api_key,
            save_tavily_api_key,
            mcp_list,
            mcp_add,
            mcp_set_enabled,
            mcp_delete,
            agent_submit,
            agent_interrupt,
            agent_approval_respond,
            agent_list_conversations,
            agent_conversation_history,
            agent_close_conversation,
            agent_resume_conversation,
            codex_session_history,
            agent_delete_conversation,
            agent_active_conversation,
            agent_session_streaming,
            agent_any_streaming,
            correct_memory,
            hard_delete_memory,
            rebuild_memory_index,
            export_memories,
            build_hermes_memory_context,
            extract_memory_candidates,
            diag_frontend_log,
            get_click_through,
            set_click_through,
            open_settings_window,
            open_chat_window,
            get_active_hermes_conversation,
            select_active_hermes_conversation,
            select_agent_workspace_folder,
            get_provider_settings,
            save_model_route,
            get_audio_settings,
            save_audio_settings,
            get_local_tts_status,
            get_perception_settings,
            save_perception_settings,
            get_proactive_settings,
            save_proactive_settings,
        get_agent_permissions,
        save_agent_permissions,
        get_codex_settings,
        save_codex_settings,
        get_wechat_settings,
        save_wechat_settings,
        wechat_login_start,
        wechat_unpair,
        get_minecraft_settings,
        save_minecraft_settings,
            get_action_directory,
            save_action_directory,
            get_custom_instructions,
            save_custom_instructions,
            poll_proactive_prompt,
            respond_to_proactive_prompt,
            take_pending_observation_context,
            report_avatar_expression,
            get_perception_runtime,
            start_perception_session,
            stop_perception_session,
            list_provider_models,
            condense_speech_text,
            transcribe_ptt,
            synthesize_tts,
            cancel_tts_synthesis
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::mpsc,
        thread,
    };

    #[test]
    fn tts_state_allows_only_one_active_request_and_cancels_by_id() {
        let state = TtsSynthesisState::default();
        let (guard, cancellation) = state.begin("first").expect("begin first request");

        assert!(state.begin("second").is_err());
        assert!(!state.cancel("second"));
        assert!(!cancellation.is_cancelled());
        assert!(state.cancel("first"));
        assert!(cancellation.is_cancelled());

        drop(guard);
        assert!(state.begin("second").is_ok());
    }

    /// D-001 回归：早退路径（未选模型 / Key 缺失 / Adapter 构造失败）曾漏掉
    /// `finish()`，导致槽位永久占用、此后所有 TTS 恒报「正在准备语音」。
    /// 现在 `begin` 返回 RAII 守卫，`?` 早退在 drop 时自动释放。
    #[test]
    fn tts_slot_is_released_when_caller_returns_early() {
        let state = TtsSynthesisState::default();

        fn early_return(state: &TtsSynthesisState) -> Result<(), String> {
            let (_slot, _cancellation) = state.begin("req-1")?;
            // 模拟「尚未选择 TTS 模型」这类早退。
            Err("尚未选择 TTS 模型".to_string())?;
            unreachable!()
        }

        assert!(early_return(&state).is_err());
        assert!(!state.is_busy(), "早退后槽位必须已释放");
        // 释放后必须能再次合成，而不是被永久锁死。
        let (guard, _) = state.begin("req-2").expect("slot reusable after early return");
        drop(guard);
        assert!(!state.is_busy());
    }

    /// panic 展开同样要释放槽位（守卫 drop 在展开路径也会执行）。
    #[test]
    fn tts_slot_is_released_on_panic_unwind() {
        let state = TtsSynthesisState::default();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let (_slot, _cancellation) = state.begin("req-panic").expect("begin");
            panic!("adapter exploded");
        }));
        assert!(result.is_err());
        assert!(!state.is_busy(), "panic 展开后槽位必须已释放");
    }

    #[test]
    fn click_through_starts_disabled() {
        let state = ClickThroughState::default();

        assert!(!state.is_enabled());
        state.set_enabled(true);
        assert!(state.is_enabled());
    }

    #[test]
    fn perception_runtime_allows_only_one_local_session() {
        let runtime = PerceptionRuntimeState::default();

        assert_eq!(runtime.phase(), PerceptionRuntimePhase::Idle);
        assert!(runtime.begin(PerceptionSessionSource::Manual).is_ok());
        assert_eq!(runtime.phase(), PerceptionRuntimePhase::LocalObservation);
        assert!(runtime.begin(PerceptionSessionSource::Manual).is_err());

        runtime.stop();
        assert_eq!(runtime.phase(), PerceptionRuntimePhase::Idle);
        assert!(runtime.snapshot().is_none());
    }

    #[test]
    fn perception_snapshot_is_kept_only_during_an_active_session() {
        let runtime = PerceptionRuntimeState::default();
        let snapshot = perception::ObservationSnapshot {
            captured_at_ms: 1,
            frame_width: 1280,
            frame_height: 720,
            window_rect: perception::WindowRect {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 720,
            },
            window_dpi: 96,
            secondary_windows_excluded: true,
            provider_upload_allowed: false,
            safety: perception::SafetyAssessment {
                scene: perception::SensitiveScene::Standard,
                blocked: true,
                frame_sanitized: true,
                password_mask_regions: Vec::new(),
                upload_block_reasons: vec![
                    perception::UploadBlockReason::VisualProviderNotConnected,
                ],
            },
            uia: perception::UiaSummary {
                total_nodes: 3,
                non_password_nodes_with_bounds: 2,
                password_controls: 1,
                password_controls_redacted: true,
                non_password_control_type_counts: Default::default(),
            },
        };

        assert!(!runtime.set_snapshot(1, snapshot.clone()));
        let session_id = runtime
            .begin(PerceptionSessionSource::Manual)
            .expect("begin observation");
        assert!(runtime.set_snapshot(session_id, snapshot.clone()));
        assert_eq!(runtime.snapshot(), Some(snapshot));

        let cancellation = StreamCancellation::default();
        assert!(runtime.begin_visual(session_id, cancellation.clone()));
        assert_eq!(runtime.phase(), PerceptionRuntimePhase::VisualUnderstanding);
        runtime.stop();
        assert!(cancellation.is_cancelled());
        assert!(runtime.snapshot().is_none());
    }

    #[test]
    fn completed_manual_observation_is_visible_and_allows_another_capture() {
        let runtime = PerceptionRuntimeState::default();
        let snapshot = perception::ObservationSnapshot {
            captured_at_ms: 1,
            frame_width: 1280,
            frame_height: 720,
            window_rect: perception::WindowRect {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 720,
            },
            window_dpi: 96,
            secondary_windows_excluded: true,
            provider_upload_allowed: true,
            safety: perception::SafetyAssessment {
                scene: perception::SensitiveScene::Standard,
                blocked: false,
                frame_sanitized: true,
                password_mask_regions: Vec::new(),
                upload_block_reasons: Vec::new(),
            },
            uia: perception::UiaSummary {
                total_nodes: 0,
                non_password_nodes_with_bounds: 0,
                password_controls: 0,
                password_controls_redacted: true,
                non_password_control_type_counts: Default::default(),
            },
        };
        let understanding = VisionUnderstandingView {
            content: "当前是代码编辑器。".to_string(),
            model: "vision-model".to_string(),
            completed_at_ms: 2,
            latency_ms: 10,
        };

        let session_id = runtime
            .begin(PerceptionSessionSource::Manual)
            .expect("begin observation");
        assert!(runtime.set_snapshot(session_id, snapshot.clone()));
        assert!(runtime.begin_visual(session_id, StreamCancellation::default()));
        assert!(runtime.finish_visual(session_id, understanding.clone()));
        assert!(runtime.finish_manual(session_id));

        let view = current_perception_view(settings::PerceptionMode::OnDemand, &runtime);
        assert_eq!(view.status, PerceptionRuntimeStatus::Idle);
        assert_eq!(view.snapshot, Some(snapshot));
        assert_eq!(view.understanding, Some(understanding));
        assert!(runtime.begin(PerceptionSessionSource::Manual).is_ok());
    }

    #[test]
    fn disabled_perception_hides_any_runtime_phase() {
        let view = perception_runtime_view(
            settings::PerceptionMode::Off,
            PerceptionRuntimePhase::LocalObservation,
            None,
            None,
            None,
            None,
        );

        assert_eq!(view.status, PerceptionRuntimeStatus::Disabled);
        assert!(view.snapshot.is_none());
    }

    fn observation_signature(window_id: u64, fingerprint: u64) -> perception::ObservationSignature {
        perception::ObservationSignature {
            window_id,
            fingerprint: perception::FrameFingerprint(fingerprint),
        }
    }

    #[test]
    fn assist_establishes_a_local_baseline_before_requesting_provider() {
        let assist = PerceptionAssistState::default();
        let generation = assist.begin_sample().expect("begin baseline sample");

        assert_eq!(
            assist.record_sample(generation, observation_signature(1, 0)),
            Some(false)
        );
        assert!(!assist.reserve_provider_call(generation, 100_000));

        assist.finish_sample(generation);
        let generation = assist.begin_sample().expect("begin changed sample");
        assert_eq!(
            assist.record_sample(generation, observation_signature(1, 0xff)),
            Some(true)
        );
        assert!(assist.reserve_provider_call(generation, 100_000));
    }

    #[test]
    fn assist_keeps_rate_limited_changes_pending() {
        let assist = PerceptionAssistState::default();
        let generation = assist.begin_sample().expect("begin baseline sample");
        assert_eq!(
            assist.record_sample(generation, observation_signature(1, 0)),
            Some(false)
        );
        assist.finish_sample(generation);

        let generation = assist.begin_sample().expect("begin first changed sample");
        assert_eq!(
            assist.record_sample(generation, observation_signature(2, 0)),
            Some(true)
        );
        assert!(assist.reserve_provider_call(generation, 100_000));
        assist.finish_sample(generation);

        let generation = assist.begin_sample().expect("begin second changed sample");
        assert_eq!(
            assist.record_sample(generation, observation_signature(3, 0)),
            Some(true)
        );
        assert!(!assist.reserve_provider_call(generation, 159_999));
        assert!(assist.reserve_provider_call(generation, 160_000));
    }

    #[test]
    fn assist_enforces_the_hourly_provider_limit() {
        let assist = PerceptionAssistState::default();
        let generation = assist.begin_sample().expect("begin baseline sample");
        assert_eq!(
            assist.record_sample(generation, observation_signature(0, 0)),
            Some(false)
        );
        assist.finish_sample(generation);

        for call in 0..ASSIST_PROVIDER_MAX_CALLS_PER_HOUR {
            let generation = assist.begin_sample().expect("begin limited sample");
            assert_eq!(
                assist.record_sample(generation, observation_signature(call as u64 + 1, 0)),
                Some(true)
            );
            assert!(assist.reserve_provider_call(
                generation,
                100_000 + call as u64 * ASSIST_PROVIDER_MIN_INTERVAL_MS
            ));
            assist.finish_sample(generation);
        }

        let generation = assist.begin_sample().expect("begin overflow sample");
        assert_eq!(
            assist.record_sample(generation, observation_signature(99, 0)),
            Some(true)
        );
        assert!(!assist.reserve_provider_call(
            generation,
            100_000 + ASSIST_PROVIDER_MAX_CALLS_PER_HOUR as u64 * ASSIST_PROVIDER_MIN_INTERVAL_MS
        ));
    }

    #[test]
    fn assist_runtime_has_distinct_idle_and_background_statuses() {
        let idle = perception_runtime_view(
            settings::PerceptionMode::Assist,
            PerceptionRuntimePhase::Idle,
            None,
            None,
            None,
            None,
        );
        let observing = perception_runtime_view(
            settings::PerceptionMode::Assist,
            PerceptionRuntimePhase::LocalObservation,
            Some(PerceptionSessionSource::Assist),
            None,
            None,
            None,
        );

        assert_eq!(idle.status, PerceptionRuntimeStatus::AssistIdle);
        assert_eq!(observing.status, PerceptionRuntimeStatus::AssistObservation);
    }

    #[test]
    fn model_list_uses_the_current_route_url_and_bearer_key() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind model server");
        let address = listener.local_addr().expect("read model server address");
        let (request_sender, request_receiver) = mpsc::channel();
        thread::spawn(move || {
            let (mut socket, _) = listener.accept().expect("accept model request");
            let _ = socket.set_read_timeout(Some(std::time::Duration::from_secs(2)));
            let mut request = [0_u8; 4_096];
            let size = socket.read(&mut request).expect("read model request");
            request_sender
                .send(String::from_utf8_lossy(&request[..size]).into_owned())
                .expect("send captured model request");
            let body = r#"{"data":[{"id":"custom-chat","owned_by":"custom"}]}"#;
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .expect("write model response");
        });

        let models = fetch_provider_models(
            &format!("http://{address}/v1"),
            settings::ProviderAuthMode::Bearer,
            Some("temporary-key"),
        )
        .expect("fetch models from current route");

        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "custom-chat");
        assert_eq!(models[0].owned_by.as_deref(), Some("custom"));
        let request = request_receiver
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("captured model request")
            .to_ascii_lowercase();
        assert!(request.starts_with("get /v1/models "));
        assert!(request.contains("authorization: bearer temporary-key"));
    }

    #[test]
    fn model_list_keeps_all_models_returned_by_the_provider() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind model server");
        let address = listener.local_addr().expect("read model server address");
        thread::spawn(move || {
            let (mut socket, _) = listener.accept().expect("accept model request");
            let _ = socket.set_read_timeout(Some(std::time::Duration::from_secs(2)));
            let mut request = [0_u8; 4_096];
            let _ = socket.read(&mut request).expect("read model request");
            let models = (0..55)
                .map(|index| {
                    serde_json::json!({
                        "id": format!("provider-model-{index:02}"),
                        "owned_by": "custom"
                    })
                })
                .collect::<Vec<_>>();
            let body = serde_json::json!({ "data": models }).to_string();
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .expect("write model response");
        });

        let models = fetch_provider_models(
            &format!("http://{address}/v1"),
            settings::ProviderAuthMode::None,
            None,
        )
        .expect("fetch complete model list");

        assert_eq!(models.len(), 55);
        assert_eq!(
            models.first().map(|model| model.id.as_str()),
            Some("provider-model-00")
        );
        assert_eq!(
            models.last().map(|model| model.id.as_str()),
            Some("provider-model-54")
        );
    }

    #[test]
    fn changed_connection_cannot_reuse_a_saved_route_key() {
        let saved_route = settings::ModelRoute::default();

        let error = api_key_for_model_list(
            ModelRouteId::Vision,
            &saved_route,
            "https://vision.example.com/v1",
            settings::ProviderAuthMode::Bearer,
            None,
        )
        .expect_err("changed connection must require a new key");

        assert!(error.contains("当前 URL 或鉴权方式与已保存连接不同"));
        assert_eq!(
            api_key_for_model_list(
                ModelRouteId::Vision,
                &saved_route,
                "https://vision.example.com/v1",
                settings::ProviderAuthMode::Bearer,
                Some("new-provider-key".to_string()),
            )
            .expect("explicit key is valid"),
            Some("new-provider-key".to_string())
        );
    }

    #[test]
    fn provider_state_changes_only_after_disk_save_succeeds() {
        let root = provider_test_dir("save-failure");
        std::fs::create_dir_all(&root).expect("create test root");
        let blocked_path = root.join("not-a-directory");
        std::fs::write(&blocked_path, "file").expect("create blocking file");
        let original = settings::PersistedSettings::default();
        let state = ProviderState {
            data_dir: Some(blocked_path),
            load_warning: Mutex::new(Some("old warning".to_string())),
            settings: Mutex::new(original.clone()),
        };
        let mut updated = original.clone();
        updated.model_routes.code.model = Some("mimo-v2.5".to_string());

        assert!(state.persist_settings(updated).is_err());
        assert_eq!(
            *state.settings.lock().expect("provider settings lock"),
            original
        );
        assert_eq!(
            state
                .load_warning
                .lock()
                .expect("provider warning lock")
                .as_deref(),
            Some("old warning")
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn successful_provider_save_clears_load_warning() {
        let data_dir = provider_test_dir("clear-warning");
        let state = ProviderState {
            data_dir: Some(data_dir.clone()),
            load_warning: Mutex::new(Some("old warning".to_string())),
            settings: Mutex::new(settings::PersistedSettings::default()),
        };
        let mut updated = settings::PersistedSettings::default();
        updated.model_routes.code.model = Some("mimo-v2.5".to_string());

        state
            .persist_settings(updated.clone())
            .expect("persist provider settings");
        assert_eq!(
            *state.settings.lock().expect("provider settings lock"),
            updated
        );
        assert!(state
            .load_warning
            .lock()
            .expect("provider warning lock")
            .is_none());

        let (loaded, warning) = settings::load(&data_dir);
        assert_eq!(loaded, updated);
        assert!(warning.is_none());

        let _ = std::fs::remove_dir_all(&data_dir);
    }

    fn provider_test_dir(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "you-ai-provider-test-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system time")
                .as_nanos()
        ))
    }
}

#[cfg(test)]
mod contract_tests {
    const HANDLER_SRC: &str = include_str!("lib.rs");

    fn handler_block() -> String {
        let start = HANDLER_SRC
            .find("generate_handler![")
            .expect("generate_handler block");
        let after = &HANDLER_SRC[start..];
        let end = after.find(']').expect("handler end");
        after[..end].to_string()
    }

    #[test]
    fn critical_commands_stay_registered() {
        let block = handler_block();
        for command in [
            "agent_submit",
            "agent_interrupt",
            "agent_approval_respond",
            "agent_list_conversations",
            "agent_conversation_history",
            "agent_resume_conversation",
            "codex_session_history",
            "get_wechat_settings",
            "save_wechat_settings",
            "wechat_login_start",
            "wechat_unpair",
            "get_minecraft_settings",
            "save_minecraft_settings",
            "agent_close_conversation",
            "agent_delete_conversation",
            "agent_active_conversation",
            "agent_session_streaming",
            "agent_any_streaming",
            "cron_list_jobs",
            "cron_create_job",
            "cron_set_enabled",
            "cron_delete_job",
            "skill_list",
            "skill_set_enabled",
            "skill_import",
            "skill_delete",
            "mcp_list",
            "mcp_add",
            "mcp_set_enabled",
            "mcp_delete",
            "get_tavily_api_key",
            "save_tavily_api_key",
            "get_usage_stats",
            "list_memories",
            "build_hermes_memory_context",
            "extract_memory_candidates",
            "select_active_hermes_conversation",
            "get_active_hermes_conversation",
            "take_pending_observation_context",
            "report_avatar_expression",
        ] {
            assert!(block.contains(command), "关键命令未注册：{command}");
        }
    }

    #[test]
    fn async_modules_forbid_blocking_calls() {
        // 用 CARGO_MANIFEST_DIR 而非相对路径：从 workspace 根跑 cargo test 时
        // 进程 CWD 不是 src-tauri，相对路径会 panic 而非断言失败（D-014）。
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        for name in ["agent.rs", "agent_tools.rs", "mcp.rs", "cron_delivery.rs"] {
            let path = root.join("src").join(name);
            let source = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("读取 {} 失败：{error}", path.display()));
            assert!(!source.contains("blocking_lock"), "{name} 含 blocking_lock");
            assert!(!source.contains("block_in_place"), "{name} 含 block_in_place");
        }
    }
}
