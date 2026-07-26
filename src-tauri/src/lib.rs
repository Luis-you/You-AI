use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{Emitter, Manager, State, WebviewWindow};
use tauri_plugin_global_shortcut::{Code, Modifiers, ShortcutState};
use tauri_plugin_window_state::StateFlags;

const CLICK_THROUGH_SHORTCUT: &str = "ctrl+shift+y";

#[derive(Default)]
struct ClickThroughState(AtomicBool);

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

#[tauri::command]
fn get_core_status() -> CoreStatus {
    CoreStatus {
        app_name: "You AI",
        version: env!("CARGO_PKG_VERSION"),
        state: "ready",
    }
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
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::POSITION | StateFlags::SIZE)
                .build(),
        )
        .plugin(shortcut_plugin)
        .invoke_handler(tauri::generate_handler![
            get_core_status,
            get_click_through,
            set_click_through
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
