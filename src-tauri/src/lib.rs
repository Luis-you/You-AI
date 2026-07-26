#[cfg(test)]
#[allow(dead_code)]
mod storage_poc;

use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};
use tauri_plugin_global_shortcut::{Code, Modifiers, ShortcutState};
use tauri_plugin_window_state::StateFlags;

const CLICK_THROUGH_SHORTCUT: &str = "ctrl+shift+y";
const MIMO_DEFAULT_BASE_URL: &str = "https://api.xiaomimimo.com/v1";
const MIMO_CREDENTIAL_TARGET: &str = "you-ai.mimo.api-key";
const MIMO_CREDENTIAL_SERVICE: &str = "You AI";
const MIMO_CREDENTIAL_ACCOUNT: &str = "MiMo API Key";
const MIMO_API_KEY_ENV: &str = "YOU_AI_MIMO_API_KEY";

#[derive(Default)]
struct ClickThroughState(AtomicBool);

struct ProviderState {
    base_url: Mutex<String>,
    selected_model: Mutex<Option<String>>,
}

impl Default for ProviderState {
    fn default() -> Self {
        Self {
            base_url: Mutex::new(MIMO_DEFAULT_BASE_URL.to_string()),
            selected_model: Mutex::new(None),
        }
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
    selected_model: Option<String>,
    has_api_key: bool,
    key_source: Option<&'static str>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProviderSettingsInput {
    base_url: String,
    api_key: Option<String>,
    selected_model: Option<String>,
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
    ProviderSettingsView {
        base_url: state.base_url.lock().expect("provider base URL lock").clone(),
        selected_model: state
            .selected_model
            .lock()
            .expect("provider model lock")
            .clone(),
        has_api_key: key_source.is_some(),
        key_source,
    }
}

#[tauri::command]
fn save_provider_settings(
    state: State<'_, ProviderState>,
    settings: ProviderSettingsInput,
) -> Result<ProviderSettingsView, String> {
    let base_url = normalize_base_url(&settings.base_url)?;
    if let Some(api_key) = settings.api_key.filter(|key| !key.trim().is_empty()) {
        let api_key = api_key.trim();
        let credential = mimo_credential()?;
        credential
            .set_password(api_key)
            .map_err(|error| format!("无法保存 MiMo API Key：{error}"))?;
        let persisted_key = credential
            .get_password()
            .map_err(|error| format!("MiMo API Key 保存后无法从 Windows 凭据管理器读取：{error}"))?;
        if persisted_key != api_key {
            return Err("MiMo API Key 保存校验失败，请重新输入。".to_string());
        }
    }

    *state.base_url.lock().expect("provider base URL lock") = base_url;
    *state.selected_model.lock().expect("provider model lock") = settings.selected_model;
    Ok(get_provider_settings(state))
}

#[tauri::command]
fn list_mimo_models(state: State<'_, ProviderState>) -> Result<Vec<ProviderModel>, String> {
    let base_url = state.base_url.lock().expect("provider base URL lock").clone();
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
    window: WebviewWindow,
    state: State<'_, ClickThroughState>,
    enabled: bool,
) -> Result<bool, String> {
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
        .manage(ProviderState::default())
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
            get_click_through,
            set_click_through,
            open_settings_window,
            get_provider_settings,
            save_provider_settings,
            list_mimo_models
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
    fn click_through_starts_disabled() {
        let state = ClickThroughState::default();

        assert!(!state.is_enabled());
        state.set_enabled(true);
        assert!(state.is_enabled());
    }
}
