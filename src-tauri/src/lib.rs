#[cfg(test)]
#[allow(dead_code)]
mod storage_poc;

mod conversation;
mod local_model;
mod local_model_protocol;
mod memory_candidates;
mod provider;
mod settings;
mod storage;

use provider::chat::{
    CallRecorder, ChatRequest, ChatStreamEvent, MimoChatAdapter, StreamCancellation,
};
use provider::tts::{MimoTtsAdapter, TtsRequest};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};
use tauri_plugin_global_shortcut::{Code, Modifiers, ShortcutState};
use tauri_plugin_window_state::StateFlags;

const CLICK_THROUGH_SHORTCUT: &str = "ctrl+shift+y";
pub(crate) const MIMO_DEFAULT_BASE_URL: &str = "https://api.xiaomimimo.com/v1";
const MIMO_CREDENTIAL_TARGET: &str = "you-ai.mimo.api-key";
const MIMO_CREDENTIAL_SERVICE: &str = "You AI";
const MIMO_CREDENTIAL_ACCOUNT: &str = "MiMo API Key";
const MIMO_API_KEY_ENV: &str = "YOU_AI_MIMO_API_KEY";
const MAX_CHAT_MESSAGE_CHARS: usize = 16_000;

#[derive(Default)]
struct ClickThroughState(AtomicBool);

/// 存储初始化结果：失败时应用继续运行，聊天等依赖存储的能力保持关闭并报告原因。
struct StorageState(Result<Arc<storage::Storage>, String>);

#[derive(Default)]
struct ChatStreamState(Mutex<Option<ActiveChat>>);

struct ActiveChat {
    request_id: String,
    cancellation: StreamCancellation,
}

#[derive(Default)]
struct TtsSynthesisState(Mutex<Option<ActiveTtsSynthesis>>);

struct ActiveTtsSynthesis {
    request_id: String,
    cancellation: StreamCancellation,
}

impl ChatStreamState {
    fn begin(&self, request_id: &str) -> Result<StreamCancellation, String> {
        let mut active = self.0.lock().expect("chat stream lock");
        if active.is_some() {
            return Err("阿洛娜正在回复，请先等待当前回复结束或取消。".to_string());
        }

        let cancellation = StreamCancellation::default();
        *active = Some(ActiveChat {
            request_id: request_id.to_string(),
            cancellation: cancellation.clone(),
        });
        Ok(cancellation)
    }

    fn cancel(&self, request_id: &str) -> bool {
        let active = self.0.lock().expect("chat stream lock");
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
        let mut active = self.0.lock().expect("chat stream lock");
        if active
            .as_ref()
            .is_some_and(|active| active.request_id == request_id)
        {
            *active = None;
        }
    }
}

impl TtsSynthesisState {
    fn begin(&self, request_id: &str) -> Result<StreamCancellation, String> {
        let mut active = self.0.lock().expect("TTS synthesis lock");
        if active.is_some() {
            return Err("阿洛娜正在准备语音，请先停止当前播报。".to_string());
        }

        let cancellation = StreamCancellation::default();
        *active = Some(ActiveTtsSynthesis {
            request_id: request_id.to_string(),
            cancellation: cancellation.clone(),
        });
        Ok(cancellation)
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
        match storage::default_data_dir() {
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
        }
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CoreStatus {
    app_name: &'static str,
    version: &'static str,
    state: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProviderSettingsView {
    base_url: String,
    chat_model: Option<String>,
    code_model: Option<String>,
    vision_model: Option<String>,
    tts_model: Option<String>,
    has_api_key: bool,
    key_source: Option<&'static str>,
    persistence_warning: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProviderSettingsInput {
    base_url: String,
    api_key: Option<String>,
    chat_model: Option<String>,
    code_model: Option<String>,
    vision_model: Option<String>,
    tts_model: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AudioSettingsView {
    microphone_enabled: bool,
    input_device_id: Option<String>,
    recognition_language: String,
    tts_enabled: bool,
    tts_voice: String,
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
struct ChatStreamInput {
    request_id: String,
    message: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ChatStreamDelta {
    request_id: String,
    content: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChatStreamCompletion {
    request_id: String,
    attempts: u32,
    latency_ms: u64,
    conversation_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    persistence_warning: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChatHistory {
    conversation: Option<storage::ConversationRecord>,
    messages: Vec<storage::MessageRecord>,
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

enum ApiKeySource {
    Credential,
    Environment,
}

#[tauri::command]
fn get_core_status() -> CoreStatus {
    CoreStatus {
        app_name: "You AI",
        version: env!("CARGO_PKG_VERSION"),
        state: "ready",
    }
}

#[tauri::command]
fn get_storage_status(state: State<'_, StorageState>) -> Result<storage::StorageStatus, String> {
    match &state.0 {
        Ok(storage) => storage.status(),
        Err(error) => Err(error.clone()),
    }
}

#[tauri::command]
fn load_recent_chat(state: State<'_, StorageState>) -> Result<ChatHistory, String> {
    let storage = match &state.0 {
        Ok(storage) => storage,
        Err(error) => return Err(format!("聊天记录服务不可用：{error}")),
    };
    let conversation = storage
        .latest_conversation()
        .map_err(|error| format!("无法恢复最近会话：{error}"))?;
    let messages = match &conversation {
        Some(conversation) => storage
            .list_messages(&conversation.id)
            .map_err(|error| format!("无法读取最近会话消息：{error}"))?,
        None => Vec::new(),
    };

    Ok(ChatHistory {
        conversation,
        messages,
    })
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

fn replace_mimo_api_key(api_key: &str) -> Result<Option<String>, String> {
    let credential = mimo_credential()?;
    let previous = match credential.get_password() {
        Ok(password) => Some(password),
        Err(keyring::Error::NoEntry) => None,
        Err(error) => return Err(format!("无法读取原 MiMo API Key：{error}")),
    };

    credential
        .set_password(api_key)
        .map_err(|error| format!("无法保存 MiMo API Key：{error}"))?;
    let verification_error = match credential.get_password() {
        Ok(persisted) if persisted == api_key => return Ok(previous),
        Ok(_) => "MiMo API Key 保存校验失败。".to_string(),
        Err(error) => format!("MiMo API Key 保存后无法从 Windows 凭据管理器读取：{error}"),
    };
    if let Err(rollback_error) = restore_mimo_api_key(previous.as_deref()) {
        return Err(format!(
            "{verification_error} 同时无法恢复原凭据：{rollback_error}"
        ));
    }
    Err(format!("{verification_error} 原凭据已恢复。"))
}

fn restore_mimo_api_key(previous: Option<&str>) -> Result<(), String> {
    let credential = mimo_credential()?;
    match previous {
        Some(password) => credential
            .set_password(password)
            .map_err(|error| format!("恢复原 MiMo API Key 失败：{error}")),
        None => match credential.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(format!("移除新 MiMo API Key 失败：{error}")),
        },
    }
}

fn normalize_model(model: Option<String>) -> Option<String> {
    model.and_then(|model| {
        let model = model.trim();
        (!model.is_empty()).then(|| model.to_string())
    })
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
    let normalized = base_url.trim().trim_end_matches('/');
    if !normalized.starts_with("https://") {
        return Err("MiMo API Base URL 必须使用 https://。".to_string());
    }
    Ok(normalized.to_string())
}

#[tauri::command]
fn get_provider_settings(state: State<'_, ProviderState>) -> ProviderSettingsView {
    let key_source = mimo_api_key().ok().map(|(_, source)| match source {
        ApiKeySource::Credential => "credential",
        ApiKeySource::Environment => "environment",
    });
    let persisted = state.settings.lock().expect("provider settings lock");
    ProviderSettingsView {
        base_url: persisted.provider.base_url.clone(),
        chat_model: persisted.provider.chat_model.clone(),
        code_model: persisted.provider.code_model.clone(),
        vision_model: persisted.provider.vision_model.clone(),
        tts_model: persisted.provider.tts_model.clone(),
        has_api_key: key_source.is_some(),
        key_source,
        persistence_warning: state
            .load_warning
            .lock()
            .expect("provider warning lock")
            .clone(),
    }
}

#[tauri::command]
fn save_provider_settings(
    state: State<'_, ProviderState>,
    settings: ProviderSettingsInput,
) -> Result<ProviderSettingsView, String> {
    let base_url = normalize_base_url(&settings.base_url)?;

    let updated = {
        let persisted = state.settings.lock().expect("provider settings lock");
        let mut persisted = persisted.clone();
        persisted.provider.base_url = base_url;
        persisted.provider.chat_model = normalize_model(settings.chat_model);
        persisted.provider.code_model = normalize_model(settings.code_model);
        persisted.provider.vision_model = normalize_model(settings.vision_model);
        persisted.provider.tts_model = normalize_model(settings.tts_model);
        persisted
    };

    let key_change = settings
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(replace_mimo_api_key)
        .transpose()?;

    if let Err(error) = state.persist_settings(updated) {
        if let Some(previous) = key_change {
            restore_mimo_api_key(previous.as_deref()).map_err(|rollback_error| {
                format!("{error}；同时无法回滚 API Key：{rollback_error}")
            })?;
        }
        return Err(error);
    }

    Ok(get_provider_settings(state))
}

#[tauri::command]
fn get_audio_settings(state: State<'_, ProviderState>) -> AudioSettingsView {
    let persisted = state.settings.lock().expect("audio settings lock");
    AudioSettingsView {
        microphone_enabled: persisted.audio.microphone_enabled,
        input_device_id: persisted.audio.input_device_id.clone(),
        recognition_language: persisted.audio.recognition_language.clone(),
        tts_enabled: persisted.audio.tts_enabled,
        tts_voice: persisted.audio.tts_voice.clone(),
        persistence_warning: state
            .load_warning
            .lock()
            .expect("provider warning lock")
            .clone(),
    }
}

#[tauri::command]
fn save_audio_settings(
    state: State<'_, ProviderState>,
    input: AudioSettingsInput,
) -> Result<AudioSettingsView, String> {
    let input_device_id = normalize_device_id(input.input_device_id)?;
    let recognition_language =
        settings::normalize_recognition_language(&input.recognition_language)?;
    let tts_voice = settings::normalize_tts_voice(&input.tts_voice)?;
    let updated = {
        let persisted = state.settings.lock().expect("audio settings lock");
        let mut persisted = persisted.clone();
        persisted.audio.microphone_enabled = input.microphone_enabled;
        persisted.audio.input_device_id = input_device_id;
        persisted.audio.recognition_language = recognition_language;
        persisted.audio.tts_enabled = input.tts_enabled;
        persisted.audio.tts_voice = tts_voice;
        persisted
    };
    state.persist_settings(updated)?;
    Ok(get_audio_settings(state))
}

#[tauri::command]
fn list_mimo_models(state: State<'_, ProviderState>) -> Result<Vec<ProviderModel>, String> {
    let base_url = state
        .settings
        .lock()
        .expect("provider settings lock")
        .provider
        .base_url
        .clone();
    let response = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .map_err(|error| format!("无法创建 MiMo 请求：{error}"))?
        .get(format!("{base_url}/models"))
        .header("api-key", mimo_api_key()?.0)
        .send()
        .map_err(|error| format!("MiMo 模型列表请求失败：{error}"))?
        .error_for_status()
        .map_err(|error| format!("MiMo 模型列表请求被拒绝：{error}"))?
        .json::<ModelListResponse>()
        .map_err(|error| format!("MiMo 模型列表响应无法解析：{error}"))?;

    Ok(response
        .data
        .into_iter()
        .map(|model| ProviderModel {
            id: model.id,
            owned_by: model.owned_by,
        })
        .collect())
}

#[tauri::command]
async fn start_chat_stream(
    app: tauri::AppHandle,
    provider_state: State<'_, ProviderState>,
    storage_state: State<'_, StorageState>,
    chat_stream_state: State<'_, ChatStreamState>,
    input: ChatStreamInput,
) -> Result<ChatStreamCompletion, String> {
    let request_id = input.request_id.trim();
    if request_id.is_empty() || request_id.len() > 128 {
        return Err("聊天请求标识无效，请重试。".to_string());
    }

    let message = input.message.trim();
    if message.is_empty() {
        return Err("请输入想对阿洛娜说的话。".to_string());
    }
    if message.chars().count() > MAX_CHAT_MESSAGE_CHARS {
        return Err(format!(
            "单条消息不能超过 {MAX_CHAT_MESSAGE_CHARS} 个字符。"
        ));
    }

    let storage = match &storage_state.0 {
        Ok(storage) => Arc::clone(storage),
        Err(error) => return Err(format!("聊天记录服务不可用：{error}")),
    };
    let conversation = storage
        .latest_conversation()
        .map_err(|error| format!("无法读取当前会话：{error}"))?;
    let history = match &conversation {
        Some(conversation) => storage
            .list_messages(&conversation.id)
            .map_err(|error| format!("无法读取当前会话消息：{error}"))?,
        None => Vec::new(),
    };
    let context = conversation::build_context(&history, message)?;

    let (base_url, model) = {
        let settings = provider_state
            .settings
            .lock()
            .expect("provider settings lock");
        let model = settings
            .provider
            .chat_model
            .clone()
            .ok_or_else(|| "尚未选择聊天模型，请在设置的模型编队中保存。".to_string())?;
        (settings.provider.base_url.clone(), model)
    };
    let api_key = mimo_api_key()?.0;
    let recorder: Arc<dyn CallRecorder> = storage.clone();
    let adapter = MimoChatAdapter::new(&base_url, api_key.clone(), recorder)
        .map_err(|error| error.message)?;
    let cancellation = chat_stream_state.begin(request_id)?;
    let event_request_id = request_id.to_string();
    let result = adapter
        .stream_chat(
            ChatRequest::new(model.clone(), context, 1_024),
            cancellation,
            |event| match event {
                ChatStreamEvent::ContentDelta(content) => app
                    .emit(
                        "chat-stream-delta",
                        ChatStreamDelta {
                            request_id: event_request_id.clone(),
                            content,
                        },
                    )
                    .map_err(|error| format!("无法发送流式聊天事件：{error}")),
            },
        )
        .await;
    let completion = result
        .map(|result| {
            let title = conversation::conversation_title(message);
            let persistence = storage.append_completed_turn(storage::CompletedTurn {
                conversation_id: conversation
                    .as_ref()
                    .map(|conversation| conversation.id.as_str()),
                new_conversation_title: &title,
                user_content: message,
                assistant_content: &result.content,
                model: &model,
                prompt_tokens: result
                    .usage
                    .prompt_tokens
                    .map(|tokens| tokens.min(i64::MAX as u64) as i64),
                completion_tokens: result
                    .usage
                    .completion_tokens
                    .map(|tokens| tokens.min(i64::MAX as u64) as i64),
            });
            let _ = result.finish_reason;

            match persistence {
                Ok((conversation, user, assistant)) => {
                    let memory_source = memory_candidates::CompletedTurnMemorySource {
                        conversation_id: conversation.id.clone(),
                        user_message_id: user.id,
                        assistant_message_id: assistant.id,
                        user_content: message.to_string(),
                    };
                    let memory_config = memory_candidates::MemoryExtractionConfig {
                        base_url: base_url.clone(),
                        model: model.clone(),
                        api_key: api_key.clone(),
                    };
                    let memory_storage = storage.clone();
                    tauri::async_runtime::spawn(async move {
                        memory_candidates::process_completed_turn(
                            memory_storage,
                            memory_config,
                            memory_source,
                        )
                        .await;
                    });

                    ChatStreamCompletion {
                        request_id: request_id.to_string(),
                        attempts: result.attempts,
                        latency_ms: result.latency.as_millis().min(u128::from(u64::MAX)) as u64,
                        conversation_id: Some(conversation.id),
                        persistence_warning: None,
                    }
                }
                Err(error) => ChatStreamCompletion {
                    request_id: request_id.to_string(),
                    attempts: result.attempts,
                    latency_ms: result.latency.as_millis().min(u128::from(u64::MAX)) as u64,
                    conversation_id: None,
                    persistence_warning: Some(format!("回复已显示，但本轮未能保存：{error}")),
                },
            }
        })
        .map_err(|error| error.message);
    chat_stream_state.finish(request_id);

    completion
}

#[tauri::command]
async fn transcribe_ptt(
    model_state: State<'_, local_model::LocalModelState>,
    settings_state: State<'_, ProviderState>,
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
    provider_state: State<'_, ProviderState>,
    storage_state: State<'_, StorageState>,
    tts_state: State<'_, TtsSynthesisState>,
    input: TtsSynthesisInput,
) -> Result<TtsSynthesisOutput, String> {
    let request_id = input.request_id.trim();
    if request_id.is_empty() || request_id.len() > 128 {
        return Err("TTS 请求标识无效，请重试。".to_string());
    }

    let (base_url, model, voice) = {
        let persisted = provider_state.settings.lock().expect("audio settings lock");
        if !persisted.audio.tts_enabled {
            return Err("播放回复已关闭，请先在阿洛娜的房间中启用。".to_string());
        }
        let model = persisted
            .provider
            .tts_model
            .clone()
            .ok_or_else(|| "尚未选择 TTS 模型，请在设置的模型编队中保存。".to_string())?;
        (
            persisted.provider.base_url.clone(),
            model,
            persisted.audio.tts_voice.clone(),
        )
    };
    let storage = match &storage_state.0 {
        Ok(storage) => Arc::clone(storage),
        Err(error) => return Err(format!("Provider 调用记录服务不可用：{error}")),
    };
    let recorder: Arc<dyn CallRecorder> = storage;
    let adapter = MimoTtsAdapter::new(&base_url, mimo_api_key()?.0, recorder)
        .map_err(|error| error.message)?;
    let cancellation = tts_state.begin(request_id)?;
    let result = adapter
        .synthesize(TtsRequest::new(model, input.text, voice), cancellation)
        .await;
    tts_state.finish(request_id);

    result
        .map(|result| TtsSynthesisOutput {
            request_id: request_id.to_string(),
            audio_base64: result.audio_base64,
            latency_ms: result.latency.as_millis().min(u128::from(u64::MAX)) as u64,
        })
        .map_err(|error| error.message)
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

#[tauri::command]
fn cancel_chat_stream(
    state: State<'_, ChatStreamState>,
    request_id: String,
) -> Result<bool, String> {
    let request_id = request_id.trim();
    if request_id.is_empty() {
        return Err("聊天请求标识无效。".to_string());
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

fn show_settings_window(app: &tauri::AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("settings") {
        window.show().map_err(|error| error.to_string())?;
        window.set_focus().map_err(|error| error.to_string())?;
        return Ok(());
    }

    WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("index.html".into()))
        .title("阿洛娜的房间 · 设置")
        .inner_size(920.0, 660.0)
        .min_inner_size(760.0, 560.0)
        .resizable(true)
        .always_on_top(true)
        .center()
        .build()
        .map(|_| ())
        .map_err(|error| format!("无法打开设置窗口：{error}"))
}

#[tauri::command]
async fn open_settings_window(app: tauri::AppHandle) -> Result<(), String> {
    show_settings_window(&app)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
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
        .manage(ProviderState::initialize())
        .manage(StorageState(
            storage::default_data_dir()
                .and_then(|dir| storage::Storage::open_in_dir(&dir))
                .map(Arc::new),
        ))
        .manage(ChatStreamState::default())
        .manage(TtsSynthesisState::default())
        .manage(local_model::LocalModelState::default())
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::POSITION | StateFlags::SIZE)
                .build(),
        )
        .plugin(shortcut_plugin)
        .setup(|app| {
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
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_core_status,
            get_storage_status,
            load_recent_chat,
            get_click_through,
            set_click_through,
            open_settings_window,
            get_provider_settings,
            save_provider_settings,
            get_audio_settings,
            save_audio_settings,
            list_mimo_models,
            start_chat_stream,
            cancel_chat_stream,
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

    #[test]
    fn core_status_reports_ready() {
        let status = get_core_status();

        assert_eq!(status.app_name, "You AI");
        assert_eq!(status.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(status.state, "ready");
    }

    #[test]
    fn chat_stream_state_allows_only_one_active_request_and_cancels_by_id() {
        let state = ChatStreamState::default();
        let cancellation = state.begin("first").expect("begin first request");

        assert!(state.begin("second").is_err());
        assert!(!state.cancel("second"));
        assert!(!cancellation.is_cancelled());
        assert!(state.cancel("first"));
        assert!(cancellation.is_cancelled());

        state.finish("first");
        assert!(state.begin("second").is_ok());
    }

    #[test]
    fn tts_state_allows_only_one_active_request_and_cancels_by_id() {
        let state = TtsSynthesisState::default();
        let cancellation = state.begin("first").expect("begin first request");

        assert!(state.begin("second").is_err());
        assert!(!state.cancel("second"));
        assert!(!cancellation.is_cancelled());
        assert!(state.cancel("first"));
        assert!(cancellation.is_cancelled());

        state.finish("first");
        assert!(state.begin("second").is_ok());
    }

    #[test]
    fn click_through_starts_disabled() {
        let state = ClickThroughState::default();

        assert!(!state.is_enabled());
        state.set_enabled(true);
        assert!(state.is_enabled());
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
        updated.provider.chat_model = Some("mimo-v2.5".to_string());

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
        updated.provider.chat_model = Some("mimo-v2.5".to_string());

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
