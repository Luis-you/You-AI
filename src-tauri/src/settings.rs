use serde::{Deserialize, Serialize};
use std::fs;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

const SETTINGS_FILE: &str = "settings.json";
const CURRENT_SCHEMA_VERSION: u32 = 16;
const DEFAULT_VISION_MODEL: &str = "mimo-v2.5";
const DEFAULT_TTS_MODEL: &str = "mimo-v2.5-tts";
pub(crate) const DEFAULT_TTS_VOICE: &str = "冰糖";
pub(crate) const DEFAULT_LOCAL_TTS_URL: &str = "http://127.0.0.1:17860";
pub(crate) const DEFAULT_RECOGNITION_LANGUAGE: &str = "zh";

/// 持久化的非敏感设置。API Key 绝不进入此文件——它只存 Windows 凭据管理器。
/// 新增字段必须保持向后兼容（`#[serde(default)]`），旧配置文件不能导致启动失败。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct PersistedSettings {
    pub(crate) schema_version: u32,
    /// 仅用于读取 schema v4 及更早的设置；保存时不再写回单一 Provider 配置。
    #[serde(default, skip_serializing)]
    pub(crate) provider: LegacyProviderSettings,
    pub(crate) model_routes: ModelRoutes,
    pub(crate) audio: AudioSettings,
    pub(crate) perception: PerceptionSettings,
    pub(crate) proactive: ProactiveSettings,
    pub(crate) agent_permissions: AgentPermissionsSettings,
    /// 用户在设置中自定义的附加系统指令，作为阿洛娜人格层的补充注入 Agent 系统提示。
    /// 非敏感数据，保存在 settings.json；为空时不注入。
    pub(crate) custom_instructions: Option<String>,
    /// Tavily 搜索 API Key 的历史残留字段：现版本存 Windows 凭据管理器
    /// （启动时自动迁移并清空本字段）。仅为反序列化兼容保留，代码不应再读取。
    #[serde(default)]
    pub(crate) tavily_api_key: Option<String>,
    /// 已启用的本地技能名列表（Skills 系统）。
    #[serde(default)]
    pub(crate) enabled_skills: Vec<String>,
    /// MCP 服务器配置列表（stdio/http）。
    #[serde(default)]
    pub(crate) mcp_servers: Vec<McpServerConfig>,
    /// Codex 外部编码 Agent 配置。
    #[serde(default)]
    pub(crate) codex: CodexSettings,
    /// 微信 iLink 移动通道配置。
    #[serde(default)]
    pub(crate) wechat: WeChatSettings,
    /// Minecraft 化身配置。
    #[serde(default)]
    pub(crate) minecraft: MinecraftSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct MinecraftSettings {
    /// 启用后注册 minecraft_companion 工具（阿洛娜可进入游戏世界）。
    pub(crate) enabled: bool,
    /// Node.js 可执行路径；为空时按 PATH 探测。
    pub(crate) node_path: Option<String>,
    /// 游戏内机器人名称（默认 Arona）。
    pub(crate) bot_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct WeChatSettings {
    /// 启用后应用启动即上线微信 Bot（需已完成扫码登录）。
    pub(crate) enabled: bool,
    /// 所有者微信用户 ID（首个发消息的用户自动配对）；只响应该用户。
    pub(crate) owner_user_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct CodexSettings {
    /// 是否启用 Codex 委派工具（coding_agent / codex_projects）。
    pub(crate) enabled: bool,
    /// codex CLI 可执行文件路径；为空时按 PATH 自动探测（codex/codex.cmd/codex.exe）。
    pub(crate) executable: Option<String>,
    /// 默认模型（如 gpt-5.1-codex）；为空用 Codex 侧默认。
    pub(crate) model: Option<String>,
    /// 默认推理强度：low | medium | high | xhigh。
    pub(crate) effort: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct McpServerConfig {
    pub(crate) name: String,
    /// "stdio" | "http"
    pub(crate) transport_kind: String,
    #[serde(default)]
    pub(crate) command: Option<String>,
    #[serde(default)]
    pub(crate) args: Vec<String>,
    #[serde(default)]
    pub(crate) url: Option<String>,
    #[serde(default)]
    pub(crate) enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct LegacyProviderSettings {
    pub(crate) base_url: String,
    #[serde(alias = "selectedModel")]
    pub(crate) chat_model: Option<String>,
    pub(crate) code_model: Option<String>,
    pub(crate) vision_model: Option<String>,
    pub(crate) tts_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ModelRoutes {
    pub(crate) code: ModelRoute,
    pub(crate) vision: ModelRoute,
    pub(crate) tts: ModelRoute,
    /// 会话标题命名；默认未配置，未配置时回退 code 路由。
    #[serde(default)]
    pub(crate) session_title: ModelRoute,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ModelRoute {
    pub(crate) base_url: String,
    pub(crate) model: Option<String>,
    pub(crate) auth_mode: ProviderAuthMode,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ProviderAuthMode {
    ApiKey,
    Bearer,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct AudioSettings {
    pub(crate) microphone_enabled: bool,
    pub(crate) input_device_id: Option<String>,
    pub(crate) recognition_language: String,
    pub(crate) tts_enabled: bool,
    pub(crate) tts_voice: String,
    pub(crate) tts_engine: TtsEngine,
    pub(crate) local_tts_url: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TtsEngine {
    #[default]
    Mimo,
    LocalCosyVoice,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct PerceptionSettings {
    pub(crate) mode: PerceptionMode,
    pub(crate) onboarding_completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ProactiveSettings {
    pub(crate) enabled: bool,
    pub(crate) quiet_start_hour: u8,
    pub(crate) quiet_end_hour: u8,
}

/// Agent 具有行动能力时的默认确认方式。它只决定是否跳过常规确认，
/// 不能绕过策略层的硬性禁止规则。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AgentPermissionMode {
    #[default]
    Ask,
    Yolo,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct AgentPermissionsSettings {
    pub(crate) command_mode: AgentPermissionMode,
    pub(crate) default_directory: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PerceptionMode {
    #[default]
    Off,
    OnDemand,
    Assist,
}

impl Default for PersistedSettings {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            provider: LegacyProviderSettings::default(),
            model_routes: ModelRoutes::default(),
            audio: AudioSettings::default(),
            perception: PerceptionSettings::default(),
            proactive: ProactiveSettings::default(),
            agent_permissions: AgentPermissionsSettings::default(),
            custom_instructions: None,
        tavily_api_key: None,
        enabled_skills: Vec::new(),
        mcp_servers: Vec::new(),
        codex: CodexSettings::default(),
        wechat: WeChatSettings::default(),
        minecraft: MinecraftSettings::default(),
        }
    }
}

impl Default for LegacyProviderSettings {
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

impl Default for ModelRoute {
    fn default() -> Self {
        Self {
            base_url: crate::MIMO_DEFAULT_BASE_URL.to_string(),
            model: None,
            auth_mode: ProviderAuthMode::ApiKey,
        }
    }
}

impl Default for ModelRoutes {
    fn default() -> Self {
        Self {
            code: ModelRoute::default(),
            vision: ModelRoute {
                model: Some(DEFAULT_VISION_MODEL.to_string()),
                ..ModelRoute::default()
            },
            tts: ModelRoute {
                model: Some(DEFAULT_TTS_MODEL.to_string()),
                ..ModelRoute::default()
            },
            session_title: ModelRoute::default(),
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
            tts_engine: TtsEngine::default(),
            local_tts_url: DEFAULT_LOCAL_TTS_URL.to_string(),
        }
    }
}

impl Default for PerceptionSettings {
    fn default() -> Self {
        Self {
            mode: PerceptionMode::Off,
            onboarding_completed: false,
        }
    }
}

impl Default for ProactiveSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            quiet_start_hour: 23,
            quiet_end_hour: 8,
        }
    }
}

impl Default for AgentPermissionsSettings {
    fn default() -> Self {
        Self {
            command_mode: AgentPermissionMode::Ask,
            default_directory: None,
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

const MAX_CUSTOM_INSTRUCTIONS_LEN: usize = 2000;

/// 校验用户自定义附加指令：trim 后为空返回 None，否则限制在 2000 字符内。
pub(crate) fn normalize_custom_instructions(value: &str) -> Result<Option<String>, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > MAX_CUSTOM_INSTRUCTIONS_LEN {
        return Err(format!("附加指令不能超过 {MAX_CUSTOM_INSTRUCTIONS_LEN} 个字符。"));
    }
    Ok(Some(trimmed.to_string()))
}

pub(crate) fn normalize_tts_voice(voice: &str) -> Result<String, String> {
    match voice.trim() {
        DEFAULT_TTS_VOICE => Ok(DEFAULT_TTS_VOICE.to_string()),
        _ => Err("当前只支持已验证的预置音色“冰糖”。".to_string()),
    }
}

pub(crate) fn normalize_local_tts_url(value: &str) -> Result<String, String> {
    let normalized = value.trim().trim_end_matches('/');
    let url = reqwest::Url::parse(normalized)
        .map_err(|error| format!("本地语音地址无效：{error}"))?;
    let loopback = matches!(url.host_str(), Some("127.0.0.1") | Some("localhost") | Some("::1"));
    if url.scheme() != "http" || !loopback || url.query().is_some() || url.fragment().is_some() {
        return Err("本地语音只能使用 HTTP 回环地址。".to_string());
    }
    Ok(normalized.to_string())
}

pub(crate) fn normalize_quiet_hours(start_hour: u8, end_hour: u8) -> Result<(u8, u8), String> {
    if start_hour > 23 || end_hour > 23 {
        return Err("安静时段只能使用 0 至 23 点。".to_string());
    }
    if start_hour == end_hour {
        return Err("安静时段的开始和结束时间不能相同。".to_string());
    }
    Ok((start_hour, end_hour))
}

pub(crate) fn normalize_provider_base_url(base_url: &str) -> Result<String, String> {
    let normalized = base_url.trim().trim_end_matches('/');
    let parsed = reqwest::Url::parse(normalized)
        .map_err(|error| format!("Provider Base URL 无效：{error}"))?;
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err("Provider Base URL 不能包含查询参数或片段。".to_string());
    }
    if parsed.scheme() == "https" {
        return Ok(normalized.to_string());
    }
    if parsed.scheme() == "http" && is_private_or_loopback_host(parsed.host_str()) {
        return Ok(normalized.to_string());
    }
    Err("Provider Base URL 必须使用 HTTPS；仅本机或局域网地址允许 HTTP。".to_string())
}

fn is_private_or_loopback_host(host: Option<&str>) -> bool {
    let Some(host) = host else {
        return false;
    };
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let Ok(address) = host.parse::<IpAddr>() else {
        return false;
    };
    match address {
        IpAddr::V4(address) => {
            address.is_loopback()
                || address.is_private()
                || address.is_link_local()
                || address.is_unspecified()
        }
        IpAddr::V6(address) => address.is_loopback() || address.is_unspecified(),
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
    if settings.schema_version < 5 {
        settings.model_routes = ModelRoutes {
            code: ModelRoute {
                base_url: settings.provider.base_url.clone(),
                model: settings.provider.code_model.clone(),
                auth_mode: ProviderAuthMode::ApiKey,
            },
            vision: ModelRoute {
                base_url: settings.provider.base_url.clone(),
                model: settings.provider.vision_model.clone(),
                auth_mode: ProviderAuthMode::ApiKey,
            },
            tts: ModelRoute {
                base_url: settings.provider.base_url.clone(),
                model: settings.provider.tts_model.clone(),
                auth_mode: ProviderAuthMode::ApiKey,
            },
            session_title: ModelRoute::default(),
        };
        settings.provider = LegacyProviderSettings::default();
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
    if let Err(_) = normalize_local_tts_url(&settings.audio.local_tts_url) {
        settings.audio.local_tts_url = DEFAULT_LOCAL_TTS_URL.to_string();
        warnings.push("本地语音地址无效，已恢复为默认地址。");
    }
    match normalize_quiet_hours(
        settings.proactive.quiet_start_hour,
        settings.proactive.quiet_end_hour,
    ) {
        Ok((start_hour, end_hour)) => {
            settings.proactive.quiet_start_hour = start_hour;
            settings.proactive.quiet_end_hour = end_hour;
        }
        Err(_) => {
            settings.proactive = ProactiveSettings::default();
            warnings.push("主动交流安静时段无效，已恢复为默认值。");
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
        !json.contains("\"apiKey\":") && !json.contains("\"api_key\":"),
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
        assert_eq!(settings.model_routes.code.base_url, crate::MIMO_DEFAULT_BASE_URL);
        assert!(warning.is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = temp_dir("roundtrip");
        let mut settings = PersistedSettings::default();
        settings.model_routes.code.model = Some("code-01".to_string());
        settings.audio.input_device_id = Some("microphone-1".to_string());
        settings.audio.recognition_language = "auto".to_string();
        settings.audio.tts_enabled = true;
        settings.audio.tts_engine = TtsEngine::LocalCosyVoice;
        settings.audio.local_tts_url = "http://127.0.0.1:17860".to_string();
        settings.perception.mode = PerceptionMode::OnDemand;
        settings.perception.onboarding_completed = true;
        settings.agent_permissions.command_mode = AgentPermissionMode::Yolo;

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
        assert_eq!(settings.model_routes.code.base_url, "https://api.xiaomimimo.com/v1");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn removed_settings_are_ignored_and_not_saved_again() {
        let dir = temp_dir("removed-settings");
        fs::write(
            dir.join(SETTINGS_FILE),
            r#"{"schemaVersion":13,"webSearch":{"baseUrl":"https://search.example.com"},"modelRoutes":{"chat":{"baseUrl":"https://chat.example.com/v1","model":"old-chat"}}}"#,
        )
        .expect("write settings with removed fields");

        let (settings, warning) = load(&dir);
        assert!(warning.is_none());
        save(&dir, &settings).expect("save normalized settings");
        let raw = fs::read_to_string(dir.join(SETTINGS_FILE)).expect("read normalized settings");
        assert!(!raw.contains("webSearch"));
        assert!(!raw.contains("old-chat"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_selected_model_migrates_to_code_route() {
        let dir = temp_dir("legacy-routes");
        fs::write(
            dir.join(SETTINGS_FILE),
            r#"{"schemaVersion":1,"provider":{"baseUrl":"https://api.xiaomimimo.com/v1","selectedModel":"mimo-v2.5"}}"#,
        )
        .expect("write legacy settings");

        let (settings, warning) = load(&dir);
        assert!(warning.is_none());
        assert_eq!(settings.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(
            settings.model_routes.code.model.as_deref(),
            Some("mimo-v2.5")
        );
        assert_eq!(
            settings.model_routes.vision.model.as_deref(),
            Some(DEFAULT_VISION_MODEL)
        );
        assert_eq!(
            settings.model_routes.tts.model.as_deref(),
            Some(DEFAULT_TTS_MODEL)
        );
        assert_eq!(settings.audio, AudioSettings::default());
        assert_eq!(settings.perception, PerceptionSettings::default());
        assert_eq!(settings.proactive, ProactiveSettings::default());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_replaces_an_existing_settings_file() {
        let dir = temp_dir("replace");
        save(&dir, &PersistedSettings::default()).expect("first save");
        let mut updated = PersistedSettings::default();
        updated.model_routes.code.model = Some("mimo-v2.5-pro".to_string());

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
        assert!(!raw.contains("\"apiKey\":"));
        assert!(!raw.contains("\"secret\""));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn schema_six_settings_ignore_removed_chat_and_add_emotion_route() {
        let dir = temp_dir("schema-six-emotion-route");
        fs::write(
            dir.join(SETTINGS_FILE),
            r#"{"schemaVersion":6,"modelRoutes":{"chat":{"baseUrl":"https://chat.example.com/v1","model":"chat-model","authMode":"bearer"},"code":{"baseUrl":"https://agent.example.com/v1","model":"agent-model","authMode":"bearer"}},"audio":{"microphoneEnabled":true,"recognitionLanguage":"zh","ttsEnabled":false,"ttsVoice":"冰糖"}}"#,
        )
        .expect("write schema six settings");

        let (settings, warning) = load(&dir);

        assert!(warning.is_none());
        assert_eq!(settings.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(settings.perception, PerceptionSettings::default());
        assert_eq!(settings.proactive, ProactiveSettings::default());
        assert_eq!(settings.model_routes.code.model.as_deref(), Some("agent-model"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn perception_mode_uses_stable_snake_case_values() {
        assert_eq!(
            serde_json::to_string(&PerceptionMode::OnDemand).expect("serialize mode"),
            r#""on_demand""#
        );
        assert_eq!(
            serde_json::from_str::<PerceptionMode>(r#""off""#).expect("deserialize mode"),
            PerceptionMode::Off
        );
        assert_eq!(
            serde_json::to_string(&PerceptionMode::Assist).expect("serialize assist mode"),
            r#""assist""#
        );
        assert!(serde_json::from_str::<PerceptionMode>(r#""assistant""#).is_err());
    }

    #[test]
    fn provider_urls_allow_https_and_private_http_only() {
        assert_eq!(
            normalize_provider_base_url(" https://api.example.com/v1/ ").expect("public HTTPS"),
            "https://api.example.com/v1"
        );
        assert_eq!(
            normalize_provider_base_url("http://127.0.0.1:8080/v1").expect("loopback HTTP"),
            "http://127.0.0.1:8080/v1"
        );
        assert_eq!(
            normalize_provider_base_url("http://192.168.31.20:8000/v1").expect("private LAN HTTP"),
            "http://192.168.31.20:8000/v1"
        );
        assert!(normalize_provider_base_url("http://api.example.com/v1").is_err());
        assert!(normalize_provider_base_url("https://api.example.com/v1?key=secret").is_err());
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

    #[test]
    fn proactive_settings_default_to_opt_in_with_valid_quiet_hours() {
        let settings = ProactiveSettings::default();

        assert!(!settings.enabled);
        assert_eq!(
            normalize_quiet_hours(settings.quiet_start_hour, settings.quiet_end_hour),
            Ok((23, 8))
        );
        assert!(normalize_quiet_hours(24, 8).is_err());
        assert!(normalize_quiet_hours(8, 8).is_err());
    }

    #[test]
    fn invalid_persisted_proactive_hours_fall_back_to_defaults() {
        let dir = temp_dir("invalid-proactive-hours");
        fs::write(
            dir.join(SETTINGS_FILE),
            r#"{"schemaVersion":8,"proactive":{"enabled":true,"quietStartHour":24,"quietEndHour":8}}"#,
        )
        .expect("write invalid proactive settings");

        let (settings, warning) = load(&dir);

        assert_eq!(settings.proactive, ProactiveSettings::default());
        assert!(warning.is_some());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn schema_eight_settings_default_to_command_approval() {
        let dir = temp_dir("schema-eight-agent-permissions");
        fs::write(
            dir.join(SETTINGS_FILE),
            r#"{"schemaVersion":8,"proactive":{"enabled":false,"quietStartHour":23,"quietEndHour":8}}"#,
        )
        .expect("write schema eight settings");

        let (settings, warning) = load(&dir);

        assert!(warning.is_none());
        assert_eq!(settings.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(
            settings.agent_permissions,
            AgentPermissionsSettings::default()
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn agent_permission_modes_use_stable_snake_case_values() {
        assert_eq!(
            serde_json::to_string(&AgentPermissionMode::Ask).expect("serialize ask"),
            r#""ask""#
        );
        assert_eq!(
            serde_json::from_str::<AgentPermissionMode>(r#""yolo""#).expect("deserialize yolo"),
            AgentPermissionMode::Yolo
        );
        assert!(serde_json::from_str::<AgentPermissionMode>(r#""allow_all""#).is_err());
    }

    #[test]
    fn custom_instructions_normalize_and_enforce_length() {
        assert_eq!(normalize_custom_instructions("").unwrap(), None);
        assert_eq!(normalize_custom_instructions("   \n  ").unwrap(), None);
        assert_eq!(
            normalize_custom_instructions(" 称呼我为老师 ").unwrap(),
            Some("称呼我为老师".to_string())
        );
        let too_long = "字".repeat(MAX_CUSTOM_INSTRUCTIONS_LEN + 1);
        assert!(normalize_custom_instructions(&too_long).is_err());
        let at_limit = "字".repeat(MAX_CUSTOM_INSTRUCTIONS_LEN);
        assert_eq!(
            normalize_custom_instructions(&at_limit).unwrap(),
            Some(at_limit)
        );
    }

    #[test]
    fn schema_v15_settings_load_with_default_custom_instructions() {
        let dir = temp_dir("v15-upgrade");
        fs::write(
            dir.join(SETTINGS_FILE),
            r#"{"schemaVersion":15,"modelRoutes":{"code":{"baseUrl":"https://a.example/v1","authMode":"api_key"}},"audio":{"microphoneEnabled":false,"recognitionLanguage":"zh","ttsEnabled":false,"ttsVoice":"冰糖","ttsEngine":"mimo","localTtsUrl":"http://127.0.0.1:17860"},"perception":{"mode":"off","onboardingCompleted":false},"proactive":{"enabled":false,"quietStartHour":23,"quietEndHour":8},"agentPermissions":{"commandMode":"ask"}}"#,
        )
        .expect("write v15 settings");

        let (settings, warning) = load(&dir);
        assert!(warning.is_none());
        assert_eq!(settings.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(settings.custom_instructions, None);

        let _ = fs::remove_dir_all(&dir);
    }
}
