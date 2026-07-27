use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const SETTINGS_FILE: &str = "settings.json";
const CURRENT_SCHEMA_VERSION: u32 = 4;
const DEFAULT_VISION_MODEL: &str = "mimo-v2.5";
const DEFAULT_TTS_MODEL: &str = "mimo-v2.5-tts";
pub(crate) const DEFAULT_TTS_VOICE: &str = "冰糖";
pub(crate) const DEFAULT_RECOGNITION_LANGUAGE: &str = "zh";

/// 持久化的非敏感设置。API Key 绝不进入此文件——它只存 Windows 凭据管理器。
/// 新增字段必须保持向后兼容（`#[serde(default)]`），旧配置文件不能导致启动失败。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct PersistedSettings {
    pub(crate) schema_version: u32,
    pub(crate) provider: ProviderSettings,
    pub(crate) audio: AudioSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ProviderSettings {
    pub(crate) base_url: String,
    #[serde(alias = "selectedModel")]
    pub(crate) chat_model: Option<String>,
    pub(crate) code_model: Option<String>,
    pub(crate) vision_model: Option<String>,
    pub(crate) tts_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct AudioSettings {
    pub(crate) microphone_enabled: bool,
    pub(crate) input_device_id: Option<String>,
    pub(crate) recognition_language: String,
    pub(crate) tts_enabled: bool,
    pub(crate) tts_voice: String,
}

impl Default for PersistedSettings {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            provider: ProviderSettings::default(),
            audio: AudioSettings::default(),
        }
    }
}

impl Default for ProviderSettings {
    fn default() -> Self {
        Self {
            base_url: crate::MIMO_DEFAULT_BASE_URL.to_string(),
            chat_model: None,
            code_model: None,
            vision_model: Some(DEFAULT_VISION_MODEL.to_string()),
            tts_model: Some(DEFAULT_TTS_MODEL.to_string()),
        }
    }
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            microphone_enabled: true,
            input_device_id: None,
            recognition_language: DEFAULT_RECOGNITION_LANGUAGE.to_string(),
            tts_enabled: false,
            tts_voice: DEFAULT_TTS_VOICE.to_string(),
        }
    }
}

pub(crate) fn normalize_recognition_language(language: &str) -> Result<String, String> {
    match language.trim().to_ascii_lowercase().as_str() {
        "zh" => Ok("zh".to_string()),
        "auto" => Ok("auto".to_string()),
        _ => Err("识别语言只能是中文或自动识别。".to_string()),
    }
}

pub(crate) fn normalize_tts_voice(voice: &str) -> Result<String, String> {
    match voice.trim() {
        DEFAULT_TTS_VOICE => Ok(DEFAULT_TTS_VOICE.to_string()),
        _ => Err("当前只支持已验证的预置音色“冰糖”。".to_string()),
    }
}

/// 读取设置；文件缺失返回默认值，文件损坏时保留默认值并返回警告说明。
/// 损坏的文件不覆盖、不删除，等用户下次保存时才被替换。
pub(crate) fn load(data_dir: &Path) -> (PersistedSettings, Option<String>) {
    let path = settings_path(data_dir);
    let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (PersistedSettings::default(), None);
        }
        Err(error) => {
            return (
                PersistedSettings::default(),
                Some(format!("无法读取设置文件，已使用默认设置：{error}")),
            );
        }
    };

    match serde_json::from_str::<PersistedSettings>(&raw) {
        Ok(settings) => upgrade(settings),
        Err(error) => (
            PersistedSettings::default(),
            Some(format!("设置文件格式无效，已使用默认设置：{error}")),
        ),
    }
}

fn upgrade(mut settings: PersistedSettings) -> (PersistedSettings, Option<String>) {
    if settings.schema_version > CURRENT_SCHEMA_VERSION {
        return (
            PersistedSettings::default(),
            Some(format!(
                "设置文件版本 {} 高于当前支持版本 {}，已使用默认设置。",
                settings.schema_version, CURRENT_SCHEMA_VERSION
            )),
        );
    }

    if settings.schema_version < 2 && settings.provider.code_model.is_none() {
        settings.provider.code_model = settings.provider.chat_model.clone();
    }
    let mut warnings = Vec::new();
    match normalize_recognition_language(&settings.audio.recognition_language) {
        Ok(language) => {
            settings.audio.recognition_language = language;
        }
        Err(_) => {
            settings.audio.recognition_language = DEFAULT_RECOGNITION_LANGUAGE.to_string();
            warnings.push("识别语言设置无效，已恢复为中文。");
        }
    }
    match normalize_tts_voice(&settings.audio.tts_voice) {
        Ok(voice) => settings.audio.tts_voice = voice,
        Err(_) => {
            settings.audio.tts_voice = DEFAULT_TTS_VOICE.to_string();
            warnings.push("播报音色设置无效，已恢复为冰糖。");
        }
    }
    settings.schema_version = CURRENT_SCHEMA_VERSION;
    let warning = (!warnings.is_empty()).then(|| warnings.join(" "));
    (settings, warning)
}

/// 原子保存：先写临时文件再重命名，避免崩溃留下半个 JSON。
pub(crate) fn save(data_dir: &Path, settings: &PersistedSettings) -> Result<(), String> {
    fs::create_dir_all(data_dir)
        .map_err(|error| format!("无法创建设置目录 {}：{error}", data_dir.display()))?;

    let json = serde_json::to_string_pretty(settings)
        .map_err(|error| format!("设置序列化失败：{error}"))?;
    debug_assert!(
        !json.to_lowercase().contains("apikey") && !json.to_lowercase().contains("api_key"),
        "settings.json 不得包含 API Key 字段"
    );

    let path = settings_path(data_dir);
    let temp_path = path.with_extension("json.tmp");
    fs::write(&temp_path, json).map_err(|error| format!("无法写入设置文件：{error}"))?;
    fs::rename(&temp_path, &path).map_err(|error| format!("无法保存设置文件：{error}"))?;
    Ok(())
}

fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join(SETTINGS_FILE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "you-ai-settings-test-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system time")
                .as_nanos()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn missing_file_returns_defaults_without_warning() {
        let dir = temp_dir("missing");
        let (settings, warning) = load(&dir);

        assert_eq!(settings, PersistedSettings::default());
        assert_eq!(settings.provider.base_url, crate::MIMO_DEFAULT_BASE_URL);
        assert!(warning.is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = temp_dir("roundtrip");
        let mut settings = PersistedSettings::default();
        settings.provider.base_url = "https://api.xiaomimimo.com/v1".to_string();
        settings.provider.chat_model = Some("mimo-v2.5".to_string());
        settings.provider.code_model = Some("mimo-v2.5-pro".to_string());
        settings.audio.input_device_id = Some("microphone-1".to_string());
        settings.audio.recognition_language = "auto".to_string();
        settings.audio.tts_enabled = true;

        save(&dir, &settings).expect("save settings");
        let (loaded, warning) = load(&dir);

        assert_eq!(loaded, settings);
        assert!(warning.is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupted_file_falls_back_to_defaults_with_warning() {
        let dir = temp_dir("corrupted");
        fs::write(dir.join(SETTINGS_FILE), "{ not valid json").expect("write corrupt file");

        let (settings, warning) = load(&dir);
        assert_eq!(settings, PersistedSettings::default());
        assert!(warning.is_some());

        // 损坏文件保持原样，等待下次保存覆盖。
        let raw = fs::read_to_string(dir.join(SETTINGS_FILE)).expect("corrupt file kept");
        assert_eq!(raw, "{ not valid json");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_fields_are_tolerated_for_forward_compat() {
        let dir = temp_dir("forward");
        fs::write(
            dir.join(SETTINGS_FILE),
            concat!(
                r#"{"schemaVersion":1,"provider":{"baseUrl":"https://api.xiaomimimo.com/v1","#,
                r#""selectedModel":null,"futureField":true},"futureSection":{}}"#
            ),
        )
        .expect("write future settings");

        let (settings, warning) = load(&dir);
        assert!(warning.is_none());
        assert_eq!(settings.provider.base_url, "https://api.xiaomimimo.com/v1");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_selected_model_migrates_to_chat_and_code_routes() {
        let dir = temp_dir("legacy-routes");
        fs::write(
            dir.join(SETTINGS_FILE),
            r#"{"schemaVersion":1,"provider":{"baseUrl":"https://api.xiaomimimo.com/v1","selectedModel":"mimo-v2.5"}}"#,
        )
        .expect("write legacy settings");

        let (settings, warning) = load(&dir);
        assert!(warning.is_none());
        assert_eq!(settings.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(settings.provider.chat_model.as_deref(), Some("mimo-v2.5"));
        assert_eq!(settings.provider.code_model.as_deref(), Some("mimo-v2.5"));
        assert_eq!(
            settings.provider.vision_model.as_deref(),
            Some(DEFAULT_VISION_MODEL)
        );
        assert_eq!(
            settings.provider.tts_model.as_deref(),
            Some(DEFAULT_TTS_MODEL)
        );
        assert_eq!(settings.audio, AudioSettings::default());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_replaces_an_existing_settings_file() {
        let dir = temp_dir("replace");
        save(&dir, &PersistedSettings::default()).expect("first save");
        let mut updated = PersistedSettings::default();
        updated.provider.chat_model = Some("mimo-v2.5-pro".to_string());

        save(&dir, &updated).expect("replace settings");
        let (loaded, warning) = load(&dir);
        assert!(warning.is_none());
        assert_eq!(loaded, updated);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saved_file_never_contains_key_material() {
        let dir = temp_dir("nosecret");
        save(&dir, &PersistedSettings::default()).expect("save settings");

        let raw = fs::read_to_string(dir.join(SETTINGS_FILE)).expect("read settings");
        let lowered = raw.to_lowercase();
        assert!(!lowered.contains("apikey"));
        assert!(!lowered.contains("api_key"));
        assert!(!lowered.contains("secret"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn recognition_language_accepts_only_supported_values() {
        assert_eq!(
            normalize_recognition_language(" ZH ").expect("Chinese language"),
            "zh"
        );
        assert_eq!(
            normalize_recognition_language("AUTO").expect("automatic language"),
            "auto"
        );
        assert!(normalize_recognition_language("en").is_err());
    }

    #[test]
    fn invalid_persisted_language_falls_back_to_chinese() {
        let dir = temp_dir("invalid-language");
        fs::write(
            dir.join(SETTINGS_FILE),
            r#"{"schemaVersion":3,"audio":{"microphoneEnabled":true,"recognitionLanguage":"invalid"}}"#,
        )
        .expect("write invalid language settings");

        let (settings, warning) = load(&dir);
        assert_eq!(
            settings.audio.recognition_language,
            DEFAULT_RECOGNITION_LANGUAGE
        );
        assert!(warning.is_some());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn schema_three_audio_settings_migrate_to_safe_tts_defaults() {
        let dir = temp_dir("schema-three-audio");
        fs::write(
            dir.join(SETTINGS_FILE),
            r#"{"schemaVersion":3,"audio":{"microphoneEnabled":false,"inputDeviceId":"mic","recognitionLanguage":"auto"}}"#,
        )
        .expect("write schema three settings");

        let (settings, warning) = load(&dir);
        assert!(warning.is_none());
        assert_eq!(settings.schema_version, CURRENT_SCHEMA_VERSION);
        assert!(!settings.audio.microphone_enabled);
        assert_eq!(settings.audio.input_device_id.as_deref(), Some("mic"));
        assert_eq!(settings.audio.recognition_language, "auto");
        assert!(!settings.audio.tts_enabled);
        assert_eq!(settings.audio.tts_voice, DEFAULT_TTS_VOICE);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tts_voice_accepts_only_the_verified_preset() {
        assert_eq!(
            normalize_tts_voice(" 冰糖 ").expect("verified preset"),
            DEFAULT_TTS_VOICE
        );
        assert!(normalize_tts_voice("voice-clone").is_err());
    }
}
