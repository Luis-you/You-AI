use serde::Serialize;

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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_core_status])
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
}
