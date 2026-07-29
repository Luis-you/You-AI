import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  BookOpen,
  Bell,
  BrainCircuit,
  Database,
  Eye,
  Heart,
  Mic2,
  MousePointer2,
  TerminalSquare,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Volume2,
} from "lucide-react";
import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";
import {
  type AudioInputDevice,
  type AudioSettings,
  defaultAudioSettings,
  listAudioInputDevices,
} from "../audio/audioSettings";
import { MemoryManager } from "./MemoryManager";
import {
  ModelRoutingManager,
  type ProviderSettings,
} from "./ModelRoutingManager";
import {
  defaultPerceptionSettings,
  loadPerceptionSettings,
  savePerceptionSettings,
  type PerceptionMode,
  type PerceptionSettings,
} from "../perception/perceptionSettings";

type SettingsPage = "home" | "models" | "agent" | "interaction" | "perception" | "voice" | "memory" | "privacy";

type RelationshipSource = "initial" | "warmth" | "embarrassment" | "delight" | "concern" | "frustration";

type RelationshipState = {
  trust: number;
  familiarity: number;
  fatigue: number;
  curiosity: number;
  updatedAtMs: number;
  lastSource: RelationshipSource;
};

type ProactiveSettings = {
  enabled: boolean;
  quietStartHour: number;
  quietEndHour: number;
  persistenceWarning: string | null;
};

type AgentPermissionMode = "ask" | "yolo";

type AgentPermissions = {
  commandMode: AgentPermissionMode;
  persistenceWarning: string | null;
};

type WebSearchSettings = {
  baseUrl: string;
  persistenceWarning: string | null;
};

type ActionDirectory = {
  directory: string | null;
  persistenceWarning: string | null;
};

type LocalTtsStatus = {
  ready: boolean;
  message: string;
  device: string | null;
  sampleRate: number | null;
};

type HermesRuntimeStatus = {
  phase: "idle" | "installing" | "starting" | "ready" | "error";
  message: string;
  installed: boolean;
  running: boolean;
};

const defaultRelationshipState: RelationshipState = {
  trust: 0.5,
  familiarity: 0,
  fatigue: 0,
  curiosity: 0.25,
  updatedAtMs: 0,
  lastSource: "initial",
};

const defaultProactiveSettings: ProactiveSettings = {
  enabled: false,
  quietStartHour: 23,
  quietEndHour: 8,
  persistenceWarning: null,
};

const defaultAgentPermissions: AgentPermissions = {
  commandMode: "ask",
  persistenceWarning: null,
};

const defaultWebSearchSettings: WebSearchSettings = {
  baseUrl: "",
  persistenceWarning: null,
};

const defaultActionDirectory: ActionDirectory = {
  directory: null,
  persistenceWarning: null,
};

const defaultLocalTtsStatus: LocalTtsStatus = {
  ready: false,
  message: "尚未检查本地语音服务。",
  device: null,
  sampleRate: null,
};

const defaultProviderSettings: ProviderSettings = {
  routes: [
    { id: "chat", label: "文本对话", baseUrl: "https://api.xiaomimimo.com/v1", model: null, authMode: "api_key", hasApiKey: false, keySource: null },
    { id: "memory", label: "记忆提炼", baseUrl: "https://api.xiaomimimo.com/v1", model: null, authMode: "api_key", hasApiKey: false, keySource: null },
    { id: "code", label: "Agent 推理", baseUrl: "https://api.xiaomimimo.com/v1", model: null, authMode: "api_key", hasApiKey: false, keySource: null },
    { id: "vision", label: "视觉理解", baseUrl: "https://api.xiaomimimo.com/v1", model: "mimo-v2.5", authMode: "api_key", hasApiKey: false, keySource: null },
    { id: "tts", label: "语音合成", baseUrl: "https://api.xiaomimimo.com/v1", model: "mimo-v2.5-tts", authMode: "api_key", hasApiKey: false, keySource: null },
    { id: "emotion", label: "情绪评估", baseUrl: "https://api.xiaomimimo.com/v1", model: null, authMode: "api_key", hasApiKey: false, keySource: null },
  ],
  persistenceWarning: null,
};

const navigation = [
  { id: "home", label: "阿洛娜", icon: Sparkles },
  { id: "models", label: "模型与服务", icon: BrainCircuit },
  { id: "agent", label: "行动与权限", icon: TerminalSquare },
  { id: "interaction", label: "桌面交互", icon: MousePointer2 },
  { id: "perception", label: "屏幕感知", icon: Eye },
  { id: "voice", label: "声音", icon: Volume2 },
  { id: "memory", label: "长期记忆", icon: Database },
  { id: "privacy", label: "隐私与数据", icon: ShieldCheck },
] as const;

function relationshipSourceLabel(source: RelationshipSource) {
  switch (source) {
    case "warmth": return "温暖";
    case "embarrassment": return "害羞";
    case "delight": return "喜悦";
    case "concern": return "担忧";
    case "frustration": return "受挫";
    default: return "初始基线";
  }
}

export function SettingsWindow() {
  const nativeRuntime = isTauri();
  const [page, setPage] = useState<SettingsPage>("home");
  const [provider, setProvider] = useState<ProviderSettings>(defaultProviderSettings);
  const [isProviderLoading, setIsProviderLoading] = useState(true);
  const [modelSettingsError, setModelSettingsError] = useState<string | null>(null);
  const [interactionMessage, setInteractionMessage] = useState<string | null>(null);
  const [clickThrough, setClickThrough] = useState(false);
  const [relationship, setRelationship] = useState<RelationshipState>(defaultRelationshipState);
  const [isRelationshipLoading, setIsRelationshipLoading] = useState(true);
  const [isRelationshipResetting, setIsRelationshipResetting] = useState(false);
  const [isRelationshipResetPending, setIsRelationshipResetPending] = useState(false);
  const [proactiveSettings, setProactiveSettings] = useState<ProactiveSettings>(defaultProactiveSettings);
  const [isProactiveLoading, setIsProactiveLoading] = useState(true);
  const [isProactiveSaving, setIsProactiveSaving] = useState(false);
  const [proactiveMessage, setProactiveMessage] = useState<string | null>(null);
  const [agentPermissions, setAgentPermissions] = useState<AgentPermissions>(defaultAgentPermissions);
  const [isAgentPermissionsLoading, setIsAgentPermissionsLoading] = useState(true);
  const [isAgentPermissionsSaving, setIsAgentPermissionsSaving] = useState(false);
  const [agentPermissionsMessage, setAgentPermissionsMessage] = useState<string | null>(null);
  const [isYoloConfirming, setIsYoloConfirming] = useState(false);
  const [webSearch, setWebSearch] = useState<WebSearchSettings>(defaultWebSearchSettings);
  const [webSearchDraft, setWebSearchDraft] = useState("");
  const [isWebSearchSaving, setIsWebSearchSaving] = useState(false);
  const [webSearchMessage, setWebSearchMessage] = useState<string | null>(null);
  const [actionDirectory, setActionDirectory] = useState<ActionDirectory>(defaultActionDirectory);
  const [actionDirectoryDraft, setActionDirectoryDraft] = useState("");
  const [isActionDirectorySaving, setIsActionDirectorySaving] = useState(false);
  const [actionDirectoryMessage, setActionDirectoryMessage] = useState<string | null>(null);
  const [hermesRuntime, setHermesRuntime] = useState<HermesRuntimeStatus>({ phase: "idle", message: "正在检查 Hermes Agent 内核…", installed: false, running: false });
  const [audioSettings, setAudioSettings] = useState<AudioSettings>(defaultAudioSettings);
  const [audioInputs, setAudioInputs] = useState<AudioInputDevice[]>([]);
  const [audioMessage, setAudioMessage] = useState("正在读取声音设置…");
  const [isAudioLoading, setIsAudioLoading] = useState(false);
  const [localTtsStatus, setLocalTtsStatus] = useState<LocalTtsStatus>(defaultLocalTtsStatus);
  const [isLocalTtsChecking, setIsLocalTtsChecking] = useState(false);
  const [perceptionSettings, setPerceptionSettings] = useState<PerceptionSettings>(defaultPerceptionSettings);
  const [perceptionMessage, setPerceptionMessage] = useState("正在读取屏幕感知设置…");
  const [isPerceptionLoading, setIsPerceptionLoading] = useState(false);
  const didLoadProvider = useRef(false);
  const didLoadAudio = useRef(false);
  const hasEditedAudio = useRef(false);
  const didLoadPerception = useRef(false);

  const refreshAudioInputs = useCallback(async () => {
    setIsAudioLoading(true);
    try {
      const devices = await listAudioInputDevices();
      setAudioInputs(devices);
      setAudioMessage(
        devices.length > 0
          ? `已发现 ${devices.length} 个麦克风设备`
          : "没有发现可用麦克风，请检查 Windows 声音设置。",
      );
    } catch (error) {
      setAudioMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setIsAudioLoading(false);
    }
  }, []);

  const refreshLocalTtsStatus = useCallback(async () => {
    if (!nativeRuntime) return;

    setIsLocalTtsChecking(true);
    try {
      const status = await invoke<LocalTtsStatus>("get_local_tts_status");
      setLocalTtsStatus(status);
    } catch (error) {
      setLocalTtsStatus({
        ready: false,
        message: error instanceof Error ? error.message : String(error),
        device: null,
        sampleRate: null,
      });
    } finally {
      setIsLocalTtsChecking(false);
    }
  }, [nativeRuntime]);

  const refreshRelationshipState = useCallback(async () => {
    if (!nativeRuntime) {
      setIsRelationshipLoading(false);
      return;
    }

    try {
      const state = await invoke<RelationshipState>("get_relationship_state");
      setRelationship(state);
    } catch {
      setInteractionMessage("无法读取关系状态；已按初始状态显示。");
    } finally {
      setIsRelationshipLoading(false);
    }
  }, [nativeRuntime]);

  useEffect(() => {
    if (didLoadProvider.current) return;
    didLoadProvider.current = true;

    if (!nativeRuntime) {
      setIsProviderLoading(false);
      setIsRelationshipLoading(false);
      setIsProactiveLoading(false);
      return;
    }

    void invoke<ProviderSettings>("get_provider_settings")
      .then((settings) => {
        setProvider(settings);
        setModelSettingsError(settings.persistenceWarning);
        setIsProviderLoading(false);
      })
      .catch(() => {
        setModelSettingsError("无法读取模型设置。请关闭设置窗口后重试。");
        setIsProviderLoading(false);
      });
    void invoke<boolean>("get_click_through").then(setClickThrough);
    void refreshRelationshipState();
    void invoke<ProactiveSettings>("get_proactive_settings")
      .then((settings) => {
        setProactiveSettings(settings);
        setProactiveMessage(settings.persistenceWarning);
      })
      .catch(() => setProactiveMessage("无法读取主动交流设置，已按关闭状态显示。"))
      .finally(() => setIsProactiveLoading(false));
    void invoke<AgentPermissions>("get_agent_permissions")
      .then((settings) => {
        setAgentPermissions(settings);
        setAgentPermissionsMessage(settings.persistenceWarning);
      })
      .catch(() => setAgentPermissionsMessage("无法读取行动权限设置，已按命令审批显示。"))
      .finally(() => setIsAgentPermissionsLoading(false));
    void invoke<WebSearchSettings>("get_web_search_settings")
      .then((settings) => {
        setWebSearch(settings);
        setWebSearchDraft(settings.baseUrl);
        setWebSearchMessage(settings.persistenceWarning);
      })
      .catch(() => setWebSearchMessage("无法读取网页搜索设置。"));
    void invoke<ActionDirectory>("get_action_directory")
      .then((directory) => {
        setActionDirectory(directory);
        setActionDirectoryDraft(directory.directory ?? "");
        setActionDirectoryMessage(directory.persistenceWarning);
      })
      .catch(() => setActionDirectoryMessage("无法读取默认行动目录。"));
    void invoke<HermesRuntimeStatus>("get_hermes_runtime_status")
      .then(setHermesRuntime)
      .catch(() => setHermesRuntime((current) => ({ ...current, phase: "error", message: "无法读取 Hermes 内核状态。" })));
  }, [nativeRuntime, refreshRelationshipState]);

  useEffect(() => {
    if (!nativeRuntime) return;
    const unlisten = listen<HermesRuntimeStatus>("hermes-runtime-status", ({ payload }) => setHermesRuntime(payload));
    return () => { void unlisten.then((stop) => stop()); };
  }, [nativeRuntime]);

  useEffect(() => {
    if (!nativeRuntime) return;

    let disposed = false;
    const unlisten = listen("relationship-updated", () => {
      if (!disposed) void refreshRelationshipState();
    });

    return () => {
      disposed = true;
      void unlisten.then((stop) => stop());
    };
  }, [nativeRuntime, refreshRelationshipState]);

  useEffect(() => {
    if (didLoadAudio.current) return;
    didLoadAudio.current = true;

    if (!nativeRuntime) {
      setAudioMessage("浏览器预览无法保存声音设置");
      return;
    }

    void invoke<AudioSettings>("get_audio_settings")
      .then((settings) => {
        if (hasEditedAudio.current) return;
        setAudioSettings(settings);
        if (settings.persistenceWarning) {
          setAudioMessage(settings.persistenceWarning);
        }
      })
      .catch(() => setAudioMessage("无法读取声音设置"));
    void refreshAudioInputs();
  }, [nativeRuntime, refreshAudioInputs]);

  useEffect(() => {
    if (audioSettings.ttsEngine === "local_cosy_voice") {
      void refreshLocalTtsStatus();
    }
  }, [audioSettings.ttsEngine, refreshLocalTtsStatus]);

  useEffect(() => {
    if (audioSettings.ttsEngine !== "local_cosy_voice" || localTtsStatus.ready) {
      return;
    }

    const retryId = window.setInterval(() => {
      void refreshLocalTtsStatus();
    }, 3_000);
    return () => window.clearInterval(retryId);
  }, [audioSettings.ttsEngine, localTtsStatus.ready, refreshLocalTtsStatus]);

  useEffect(() => {
    if (didLoadPerception.current) return;
    didLoadPerception.current = true;

    if (!nativeRuntime) {
      setPerceptionMessage("浏览器预览无法保存屏幕感知设置");
      return;
    }

    void loadPerceptionSettings()
      .then((settings) => {
        setPerceptionSettings(settings);
        setPerceptionMessage(settings.persistenceWarning ?? "按需模式只在主窗口由你主动发起单帧观察。");
      })
      .catch(() => setPerceptionMessage("无法读取屏幕感知设置，已按关闭状态显示。"));
  }, [nativeRuntime]);

  const toggleClickThrough = async () => {
    if (!nativeRuntime) return;

    try {
      const enabled = await invoke<boolean>("set_click_through", { enabled: !clickThrough });
      setClickThrough(enabled);
      setInteractionMessage(null);
    } catch {
      setInteractionMessage("鼠标穿透切换失败。请使用 Ctrl+Shift+Y 恢复交互。" );
    }
  };

  const resetRelationshipState = async () => {
    if (!nativeRuntime) return;

    setIsRelationshipResetting(true);
    try {
      const reset = await invoke<RelationshipState>("reset_relationship_state");
      setRelationship(reset);
      setIsRelationshipResetPending(false);
      setInteractionMessage("关系状态已清除并恢复为初始基线。聊天和长期记忆不受影响。");
    } catch (error) {
      setInteractionMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setIsRelationshipResetting(false);
    }
  };

  const saveProactiveSettings = async () => {
    if (!nativeRuntime) return;

    setIsProactiveSaving(true);
    try {
      const saved = await invoke<ProactiveSettings>("save_proactive_settings", {
        input: {
          enabled: proactiveSettings.enabled,
          quietStartHour: proactiveSettings.quietStartHour,
          quietEndHour: proactiveSettings.quietEndHour,
        },
      });
      setProactiveSettings(saved);
      setProactiveMessage(
        saved.enabled
          ? `已开启主动交流。${saved.quietStartHour}:00 至 ${saved.quietEndHour}:00 保持安静，本次运行最多两次。`
          : "主动交流已关闭。阿洛娜不会自行显示提醒。",
      );
    } catch (error) {
      setProactiveMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setIsProactiveSaving(false);
    }
  };

  const saveAudioSettings = async (settingsToSave = audioSettings) => {
    if (!nativeRuntime) return;

    setIsAudioLoading(true);
    try {
      const saved = await invoke<AudioSettings>("save_audio_settings", {
        input: {
          microphoneEnabled: settingsToSave.microphoneEnabled,
          inputDeviceId: settingsToSave.inputDeviceId,
          recognitionLanguage: settingsToSave.recognitionLanguage,
          ttsEnabled: settingsToSave.ttsEnabled,
          ttsVoice: settingsToSave.ttsVoice,
          ttsEngine: settingsToSave.ttsEngine,
          localTtsUrl: settingsToSave.localTtsUrl,
        },
      });
      setAudioSettings(saved);
      if (saved.ttsEngine === "local_cosy_voice") {
        await refreshLocalTtsStatus();
        setAudioMessage("声音设置已保存。本地 CosyVoice 会在下一条回复时生效。");
      } else {
        setAudioMessage("声音设置已保存；下一次按住说话或收到回复时立即生效。");
      }
    } catch (error) {
      setAudioMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setIsAudioLoading(false);
    }
  };

  const changeTtsEngine = (ttsEngine: AudioSettings["ttsEngine"]) => {
    hasEditedAudio.current = true;
    const next = { ...audioSettings, ttsEngine };
    setAudioSettings(next);
    void saveAudioSettings(next);
  };

  const saveSelectedPerceptionMode = async () => {
    if (!nativeRuntime) return;

    setIsPerceptionLoading(true);
    try {
      const saved = await savePerceptionSettings(perceptionSettings.mode);
      setPerceptionSettings(saved);
      setPerceptionMessage(
        saved.mode === "on_demand"
          ? "已保存为按需模式。通过本地安全检查的单帧可交给已配置的视觉模型理解。"
          : saved.mode === "assist"
            ? "低频辅助已开启。仅在本地发现明显变化且通过限流后发送离散单帧。"
            : "屏幕感知已关闭。",
      );
    } catch (error) {
      setPerceptionMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setIsPerceptionLoading(false);
    }
  };

  const saveAgentPermissionMode = async (commandMode: AgentPermissionMode) => {
    if (!nativeRuntime) return;

    setIsAgentPermissionsSaving(true);
    try {
      const saved = await invoke<AgentPermissions>("save_agent_permissions", {
        input: { commandMode },
      });
      await invoke("set_hermes_yolo_mode", { input: { enabled: saved.commandMode === "yolo" } });
      setAgentPermissions(saved);
      setIsYoloConfirming(false);
      setAgentPermissionsMessage(
        saved.commandMode === "yolo"
          ? "全部允许已开启。不可恢复的系统操作仍会被拦截。"
          : "命令审批已开启。执行可能改动文件或系统的操作前会询问。",
      );
    } catch (error) {
      setAgentPermissionsMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setIsAgentPermissionsSaving(false);
    }
  };

  const saveWebSearch = async () => {
    if (!nativeRuntime) return;
    setIsWebSearchSaving(true);
    try {
      const saved = await invoke<WebSearchSettings>("save_web_search_settings", {
        input: { baseUrl: webSearchDraft },
      });
      setWebSearch(saved);
      setWebSearchDraft(saved.baseUrl);
      setWebSearchMessage(saved.baseUrl ? "网页搜索已保存。" : "网页搜索已关闭。");
    } catch (error) {
      setWebSearchMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setIsWebSearchSaving(false);
    }
  };

  const chooseActionDirectory = async () => {
    if (!nativeRuntime) return;
    try {
      const selected = await invoke<string | null>("select_agent_workspace_folder");
      if (selected) setActionDirectoryDraft(selected);
    } catch (error) {
      setActionDirectoryMessage(error instanceof Error ? error.message : String(error));
    }
  };

  const saveActionDirectory = async () => {
    if (!nativeRuntime) return;
    setIsActionDirectorySaving(true);
    try {
      const saved = await invoke<ActionDirectory>("save_action_directory", {
        input: { directory: actionDirectoryDraft },
      });
      setActionDirectory(saved);
      setActionDirectoryDraft(saved.directory ?? "");
      setActionDirectoryMessage(saved.directory ? "默认行动目录已保存。" : "未设置默认行动目录。");
    } catch (error) {
      setActionDirectoryMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setIsActionDirectorySaving(false);
    }
  };

  const routeById = new Map(provider.routes.map((route) => [route.id, route]));
  const routeState = (routeId: "chat" | "memory" | "code" | "vision" | "tts" | "emotion") => {
    const route = routeById.get(routeId);
    return route?.model && route.hasApiKey
      ? { model: route.model, state: "路由已选择", tone: "pending" }
      : { model: route?.model ?? "尚未选择", state: "等待连接", tone: "idle" };
  };
  const chatRoute = routeState("chat");
  const memoryRoute = routeState("memory");
  const codeRoute = routeState("code");
  const visionRoute = routeState("vision");
  const ttsRoute = routeState("tts");
  const emotionRoute = routeState("emotion");
  const relationshipMetrics = [
    { label: "信任", value: relationship.trust },
    { label: "熟悉感", value: relationship.familiarity },
    { label: "疲劳", value: relationship.fatigue },
    { label: "好奇", value: relationship.curiosity },
  ];
  const capabilityRows = [
    { name: "文本对话", ...chatRoute },
    { name: "记忆提炼", ...memoryRoute },
    { name: "Agent 推理", ...codeRoute },
    { name: "视觉理解", model: visionRoute.model, state: "安全离散单帧", tone: visionRoute.model ? "ready" : "idle" },
    { name: "情绪评估", model: emotionRoute.model, state: emotionRoute.model ? "受控语义评估" : "未配置，保持中性", tone: emotionRoute.model ? "ready" : "idle", icon: Heart },
    {
      name: "语音合成",
      model: audioSettings.ttsEngine === "local_cosy_voice" ? "CosyVoice 3（本地）" : ttsRoute.model,
      state: audioSettings.ttsEngine === "local_cosy_voice"
        ? (localTtsStatus.ready ? "本地 GPU 已就绪" : localTtsStatus.message)
        : (audioSettings.ttsEnabled ? "回复播报已开启" : "可用，当前关闭"),
      tone: "ready",
    },
    { name: "语音识别", model: "Whisper.cpp（本地）", state: "PTT 已验证", tone: "ready" },
    { name: "长期记忆", model: "BGE-M3 + SQLite", state: "受控召回已启用", tone: "ready" },
  ];
  const audioInputOptions =
    audioSettings.inputDeviceId &&
    !audioInputs.some((device) => device.deviceId === audioSettings.inputDeviceId)
      ? [
          {
            deviceId: audioSettings.inputDeviceId,
            label: "已保存的设备（当前不可用）",
          },
          ...audioInputs,
        ]
      : audioInputs;

  return (
    <main className="settings-room">
      <aside className="settings-nav" aria-label="设置导航">
        <div className="settings-mark">
          <span className="settings-mark__badge" aria-hidden="true"><Sparkles size={17} /></span>
          <div>
            <span>设置</span>
            <strong>阿洛娜</strong>
          </div>
        </div>
        <nav>
          {navigation.map(({ id, label, icon: Icon }) => (
            <button
              className={`settings-nav__item${page === id ? " settings-nav__item--active" : ""}`}
              key={id}
              type="button"
              onClick={() => setPage(id)}
            >
              <Icon size={17} aria-hidden="true" />
              {label}
            </button>
          ))}
        </nav>
      </aside>

      <section className="settings-content">
        {page === "home" && (
          <>
            <header className="room-heading">
              <span className="room-heading__eyebrow">阿洛娜</span>
              <h1>设置</h1>
              <p>管理桌宠、声音、记忆和隐私。</p>
            </header>
            <div className="companion-card">
              <div className="companion-card__seal" aria-hidden="true"><BookOpen size={20} /></div>
              <div>
                <span>当前形象</span>
                <strong>阿洛娜 4.6</strong>
                <p>Live2D 已就绪</p>
              </div>
              <button type="button" onClick={() => setPage("models")}>能力连接</button>
            </div>
            <section className="capability-list" aria-label="阿洛娜能力状态">
              {capabilityRows.map((item) => (
                <article className="capability-row" key={item.name}>
                  <span className={`capability-row__dot capability-row__dot--${item.tone}`} aria-hidden="true" />
                  <div>
                    <strong>{item.name}</strong>
                    <span>{item.model}</span>
                  </div>
                  <em>{item.state}</em>
                </article>
              ))}
            </section>
          </>
        )}

        {page === "models" && (
          <>
            <header className="room-heading room-heading--compact">
              <span className="room-heading__eyebrow">能力连接</span>
              <h1>模型与服务</h1>
              <p>分别配置对话、记忆、感知和语音服务。</p>
            </header>
            {modelSettingsError && <p className="routing-board__error" role="alert">{modelSettingsError}</p>}
            {isProviderLoading
              ? <p className="routing-board__error" aria-live="polite">正在读取模型路由…</p>
              : <ModelRoutingManager settings={provider} onSaved={(saved) => { setProvider(saved); setModelSettingsError(saved.persistenceWarning); }} />}
          </>
        )}

        {page === "agent" && (
          <>
            <header className="room-heading room-heading--compact">
              <span className="room-heading__eyebrow">行动与权限</span>
              <h1>阿洛娜如何行动</h1>
              <p>聊天中的工具由模型选择；这里决定遇到可能改动环境的操作时怎么处理。</p>
            </header>
            <section className="agent-search-settings" aria-label="Hermes Agent 内核">
              <div><strong>Hermes Agent 内核</strong><p>{hermesRuntime.message}</p></div>
              <footer>
                <span>{hermesRuntime.phase === "ready" ? "已连接" : hermesRuntime.phase === "error" ? "需要重试" : "正在准备"}</span>
                {hermesRuntime.phase !== "ready" && <button className="room-secondary-button" type="button" onClick={() => void invoke("start_hermes_runtime")}>重试启动</button>}
              </footer>
            </section>
            <section className="agent-permission-grid" aria-label="命令审批方式">
              <button
                className={`agent-permission-card${agentPermissions.commandMode === "ask" ? " agent-permission-card--selected" : ""}`}
                type="button"
                disabled={isAgentPermissionsLoading || isAgentPermissionsSaving}
                onClick={() => void saveAgentPermissionMode("ask")}
              >
                <span className="agent-permission-card__mark" aria-hidden="true"><ShieldCheck size={18} /></span>
                <strong>命令审批</strong>
                <p>执行可能修改文件或系统的操作前询问。</p>
              </button>
              <button
                className={`agent-permission-card${agentPermissions.commandMode === "yolo" ? " agent-permission-card--selected" : ""}`}
                type="button"
                disabled={isAgentPermissionsLoading || isAgentPermissionsSaving}
                onClick={() => setIsYoloConfirming(true)}
              >
                <span className="agent-permission-card__mark agent-permission-card__mark--warm" aria-hidden="true"><TerminalSquare size={18} /></span>
                <strong>全部允许</strong>
                <p>已启用的行动自动执行，不再逐项确认。</p>
              </button>
            </section>
            {isYoloConfirming && (
              <section className="agent-yolo-confirm" role="alert">
                <div>
                  <strong>确认开启全部允许？</strong>
                  <p>阿洛娜会自动执行已启用的行动。格式化磁盘、裸设备写入、关机和重启等不可恢复操作始终禁止。</p>
                </div>
                <div className="agent-yolo-confirm__actions">
                  <button className="room-secondary-button" type="button" disabled={isAgentPermissionsSaving} onClick={() => setIsYoloConfirming(false)}>取消</button>
                  <button className="room-danger-button" type="button" disabled={isAgentPermissionsSaving} onClick={() => void saveAgentPermissionMode("yolo")}>{isAgentPermissionsSaving ? "正在保存…" : "确认开启"}</button>
                </div>
              </section>
            )}
            <section className="agent-permission-note">
              <ShieldCheck size={18} aria-hidden="true" />
              <div><strong>始终保留的边界</strong><p>全部允许不会开放未启用的能力，也不能绕过不可恢复操作的硬性禁止规则。</p></div>
            </section>
            <section className="agent-search-settings" aria-label="默认行动目录">
              <div><strong>默认行动目录</strong><p>终端未指定目录时从这里开始；阿洛娜仍可按你的要求使用其他绝对路径，不会被锁在此处。</p></div>
              <label><span>文件夹</span><div className="agent-search-settings__path"><input value={actionDirectoryDraft} placeholder="未设置" onChange={(event) => setActionDirectoryDraft(event.target.value)} /><button className="room-secondary-button" type="button" onClick={() => void chooseActionDirectory()}>选择文件夹</button></div></label>
              <footer><span>{actionDirectory.directory ? "已启用" : "使用程序启动目录"}</span><button className="room-secondary-button" type="button" disabled={isActionDirectorySaving} onClick={() => void saveActionDirectory()}>{isActionDirectorySaving ? "正在保存…" : "保存目录"}</button></footer>
            </section>
            <section className="agent-search-settings" aria-label="网页搜索">
              <div><strong>网页搜索</strong><p>用于天气、新闻和资料查询。填写支持 JSON API 的 SearXNG 地址，例如你的自建实例。</p></div>
              <label><span>SearXNG 地址</span><input value={webSearchDraft} placeholder="https://search.example.com" onChange={(event) => setWebSearchDraft(event.target.value)} /></label>
              <footer><span>{webSearch.baseUrl ? "已启用" : "未配置"}</span><button className="room-secondary-button" type="button" disabled={isWebSearchSaving} onClick={() => void saveWebSearch()}>{isWebSearchSaving ? "正在保存…" : "保存搜索服务"}</button></footer>
            </section>
            <p className="voice-settings-note" aria-live="polite">{agentPermissionsMessage ?? "命令审批已启用。"}</p>
            {actionDirectoryMessage && <p className="voice-settings-note" aria-live="polite">{actionDirectoryMessage}</p>}
            {webSearchMessage && <p className="voice-settings-note" aria-live="polite">{webSearchMessage}</p>}
          </>
        )}

        {page === "interaction" && (
          <>
            <header className="room-heading room-heading--compact"><span className="room-heading__eyebrow">桌面交互</span><h1>交互设置</h1><p>桌宠不会抢占桌面操作。</p></header>
            <section className="preference-card">
              <div><strong>鼠标穿透</strong><p>开启后阿洛娜不会拦截鼠标点击；按 Ctrl+Shift+Y 可立即恢复交互。</p></div>
              <button className={`room-switch${clickThrough ? " room-switch--on" : ""}`} type="button" role="switch" aria-checked={clickThrough} onClick={toggleClickThrough}><span /></button>
            </section>
            <section className="relationship-card" aria-label="关系状态">
              <header>
                <span className="relationship-card__icon"><Heart size={17} aria-hidden="true" /></span>
                <div><strong>关系状态</strong><p>只记录受控内部事件，不读取聊天原文；可随时完整清除。</p></div>
              </header>
              <div className="relationship-card__metrics">
                {relationshipMetrics.map(({ label, value }) => (
                  <div key={label}>
                    <span>{label}</span><strong>{Math.round(value * 100)}%</strong>
                  </div>
                ))}
              </div>
              <footer>
                <p>{isRelationshipLoading ? "正在读取关系状态…" : `最近来源：${relationshipSourceLabel(relationship.lastSource)}。疲劳衰减更快，其余变量缓慢回归基线。`}</p>
                {isRelationshipResetPending ? (
                  <div className="relationship-card__actions">
                    <button className="room-secondary-button" type="button" disabled={isRelationshipResetting} onClick={() => setIsRelationshipResetPending(false)}>取消</button>
                    <button className="room-danger-button" type="button" disabled={isRelationshipResetting} onClick={() => void resetRelationshipState}>{isRelationshipResetting ? "正在清除…" : "确认清除"}</button>
                  </div>
                ) : (
                  <button className="room-secondary-button" type="button" disabled={isRelationshipLoading} onClick={() => setIsRelationshipResetPending(true)}>清除关系状态</button>
                )}
              </footer>
            </section>
            <section className="proactive-card" aria-label="主动交流">
              <header>
                <span className="proactive-card__icon"><Bell size={17} aria-hidden="true" /></span>
                <div><strong>主动交流</strong><p>关闭后不会主动提醒。开启后仅在可交互、非安静时段按本地规则提醒。</p></div>
                <button
                  className={`room-switch${proactiveSettings.enabled ? " room-switch--on" : ""}`}
                  type="button"
                  role="switch"
                  aria-checked={proactiveSettings.enabled}
                  disabled={isProactiveLoading || isProactiveSaving}
                  onClick={() => setProactiveSettings((current) => ({ ...current, enabled: !current.enabled }))}
                ><span /></button>
              </header>
              <div className="proactive-card__hours">
                <label>安静开始
                  <select value={proactiveSettings.quietStartHour} disabled={isProactiveLoading || isProactiveSaving} onChange={(event) => setProactiveSettings((current) => ({ ...current, quietStartHour: Number(event.target.value) }))}>
                    {Array.from({ length: 24 }, (_, hour) => <option key={hour} value={hour}>{`${hour}:00`}</option>)}
                  </select>
                </label>
                <span>至</span>
                <label>安静结束
                  <select value={proactiveSettings.quietEndHour} disabled={isProactiveLoading || isProactiveSaving} onChange={(event) => setProactiveSettings((current) => ({ ...current, quietEndHour: Number(event.target.value) }))}>
                    {Array.from({ length: 24 }, (_, hour) => <option key={hour} value={hour}>{`${hour}:00`}</option>)}
                  </select>
                </label>
              </div>
              <footer>
                <p>{proactiveMessage ?? "连续使用 30 分钟后才可能提示；每次回应后静默 8 小时。提醒只提供“稍后”或进入聊天，不调用模型。"}</p>
                <button className="room-primary-button" type="button" disabled={isProactiveLoading || isProactiveSaving} onClick={() => void saveProactiveSettings()}>{isProactiveSaving ? "正在保存…" : "保存主动交流"}</button>
              </footer>
            </section>
            {interactionMessage && <p className="voice-settings-note" role="alert">{interactionMessage}</p>}
          </>
        )}

        {page === "perception" && (
          <>
            <header className="room-heading room-heading--compact">
              <span className="room-heading__eyebrow">屏幕感知</span>
              <h1>屏幕感知</h1>
              <p>原图不保存；只有通过本地检查的画面才会发送给视觉服务。</p>
            </header>
            <section className="perception-mode-grid" aria-label="屏幕感知模式">
              <PerceptionModeCard
                mode="off"
                selected={perceptionSettings.mode === "off"}
                title="关闭"
                detail="阿洛娜不会观察屏幕。新安装和跳过首次引导时均保持此状态。"
                onSelect={(mode) => setPerceptionSettings((current) => ({ ...current, mode }))}
              />
              <PerceptionModeCard
                mode="on_demand"
                selected={perceptionSettings.mode === "on_demand"}
                title="按需"
                detail="仅在你后续主动点击“观察”时工作；不会后台持续读取屏幕。"
                onSelect={(mode) => setPerceptionSettings((current) => ({ ...current, mode }))}
              />
              <PerceptionModeCard
                mode="assist"
                selected={perceptionSettings.mode === "assist"}
                title="低频辅助"
                detail="每 30 秒在本地检查一次；无明显变化不请求模型，视觉请求至少间隔 60 秒且每小时不超过 10 次。"
                onSelect={(mode) => setPerceptionSettings((current) => ({ ...current, mode }))}
              />
            </section>
            <section className="perception-privacy-note">
              <ShieldCheck size={19} aria-hidden="true" />
              <div>
                <strong>本地隐私防线</strong>
                <p>密码、支付、私密聊天等窗口不会上传。</p>
              </div>
            </section>
            <div className="perception-settings-actions">
              <button className="room-primary-button" type="button" disabled={isPerceptionLoading} onClick={saveSelectedPerceptionMode}>
                {isPerceptionLoading ? "正在保存…" : "保存感知模式"}
              </button>
              <p className="voice-settings-note" aria-live="polite">{perceptionMessage}</p>
            </div>
          </>
        )}
        {page === "voice" && (
          <>
            <header className="room-heading room-heading--compact">
              <span className="room-heading__eyebrow">声音</span>
              <h1>语音设置</h1>
              <p>录音和合成音频不会写入文件。</p>
            </header>
            <section className="preference-card">
              <div>
                <strong>允许麦克风</strong>
                <p>关闭后，“按住说”不会申请麦克风权限，文字聊天仍可正常使用。</p>
              </div>
              <button
                className={`room-switch${audioSettings.microphoneEnabled ? " room-switch--on" : ""}`}
                type="button"
                role="switch"
                aria-checked={audioSettings.microphoneEnabled}
                onClick={() =>
                  setAudioSettings((current) => ({
                    ...current,
                    microphoneEnabled: !current.microphoneEnabled,
                  }))
                }
              >
                <span />
              </button>
            </section>
            <section className="preference-card preference-card--spaced">
              <div>
                <strong>播放回复</strong>
                <p>通过语音服务朗读回复；发送消息或按住说话会停止。</p>
              </div>
              <button
                className={`room-switch${audioSettings.ttsEnabled ? " room-switch--on" : ""}`}
                type="button"
                role="switch"
                aria-checked={audioSettings.ttsEnabled}
                onClick={() =>
                  setAudioSettings((current) => ({
                    ...current,
                    ttsEnabled: !current.ttsEnabled,
                  }))
                }
              >
                <span />
              </button>
            </section>
            <section className="voice-settings-card" aria-label="语音合成设置">
              <div className="voice-settings-card__heading">
                <span><Volume2 size={18} aria-hidden="true" /></span>
                <div>
                  <strong>回复声音</strong>
                  <p>本地模式只在这台电脑上处理回复文本和音频。</p>
                </div>
              </div>
              <div className="voice-settings-grid">
                <label>
                  <span>语音引擎</span>
                  <select
                    value={audioSettings.ttsEngine}
                    disabled={isAudioLoading}
                    onChange={(event) => changeTtsEngine(event.target.value as AudioSettings["ttsEngine"])}
                  >
                    <option value="mimo">MiMo 云端</option>
                    <option value="local_cosy_voice">本地 CosyVoice（GPU）</option>
                  </select>
                </label>
                {audioSettings.ttsEngine === "local_cosy_voice" ? (
                  <label>
                    <span>本地服务地址</span>
                    <input
                      value={audioSettings.localTtsUrl}
                      disabled={isAudioLoading}
                      spellCheck={false}
                      onChange={(event) =>
                        setAudioSettings((current) => ({ ...current, localTtsUrl: event.target.value }))
                      }
                    />
                  </label>
                ) : (
                  <label>
                    <span>云端音色</span>
                    <input value="冰糖" disabled readOnly />
                  </label>
                )}
              </div>
              {audioSettings.ttsEngine === "local_cosy_voice" && (
                <div className="voice-settings-actions">
                  <button
                    className="room-secondary-button"
                    type="button"
                    disabled={isLocalTtsChecking || isAudioLoading}
                    onClick={() => void refreshLocalTtsStatus()}
                  >
                    <RefreshCw className={isLocalTtsChecking ? "spin" : undefined} size={15} aria-hidden="true" />
                    检查服务
                  </button>
                  <p className="voice-settings-note" aria-live="polite">
                    {localTtsStatus.ready
                      ? `${localTtsStatus.device ?? "本地 GPU"} · ${localTtsStatus.sampleRate ? `${localTtsStatus.sampleRate / 1000} kHz` : "已就绪"}`
                      : localTtsStatus.message}
                  </p>
                </div>
              )}
            </section>
            <section className="voice-settings-card" aria-label="语音识别设置">
              <div className="voice-settings-card__heading">
                <span><Mic2 size={18} aria-hidden="true" /></span>
                <div>
                  <strong>本地语音识别</strong>
                  <p>Whisper large-v3-turbo · CUDA 优先，CPU 自动回退</p>
                </div>
              </div>
              <div className="voice-settings-grid">
                <label>
                  <span>输入设备</span>
                  <select
                    value={audioSettings.inputDeviceId ?? ""}
                    disabled={!audioSettings.microphoneEnabled || isAudioLoading}
                    onChange={(event) =>
                      setAudioSettings((current) => ({
                        ...current,
                        inputDeviceId: event.target.value || null,
                      }))
                    }
                  >
                    <option value="">使用系统默认麦克风</option>
                    {audioInputOptions.map((device) => (
                      <option key={device.deviceId} value={device.deviceId}>{device.label}</option>
                    ))}
                  </select>
                </label>
                <label>
                  <span>识别语言</span>
                  <select
                    value={audioSettings.recognitionLanguage}
                    disabled={isAudioLoading}
                    onChange={(event) =>
                      setAudioSettings((current) => ({
                        ...current,
                        recognitionLanguage: event.target.value as AudioSettings["recognitionLanguage"],
                      }))
                    }
                  >
                    <option value="zh">中文</option>
                    <option value="auto">自动识别</option>
                  </select>
                </label>
              </div>
              <div className="voice-settings-actions">
                <button
                  className="room-secondary-button"
                  type="button"
                  disabled={!audioSettings.microphoneEnabled || isAudioLoading}
                  onClick={() => void refreshAudioInputs()}
                >
                  <RefreshCw className={isAudioLoading ? "spin" : undefined} size={15} aria-hidden="true" />
                  刷新设备
                </button>
                <button className="room-primary-button" type="button" disabled={isAudioLoading} onClick={() => void saveAudioSettings()}>
                  保存声音设置
                </button>
              </div>
              <p className="voice-settings-note" aria-live="polite">{audioMessage}</p>
              <p className="voice-settings-footnote">
                {audioSettings.ttsEngine === "local_cosy_voice"
                  ? "CosyVoice 使用已授权的阿洛娜参考音色；服务仅接受本机回环连接。"
                  : "首次使用后可刷新麦克风列表。回复播报使用预置音色“冰糖”。"}
              </p>
            </section>
          </>
        )}
        {page === "memory" && <MemoryManager />}
        {page === "privacy" && <ComingSoon icon={<ShieldCheck size={22} />} title="数据由你掌控" detail="API Key 使用 Windows 凭据管理器，会话和长期记忆使用 SQLCipher 加密；截图、音频和完整数据导出仍待后续接入。" />}
      </section>
    </main>
  );
}

function ComingSoon({ icon, title, detail }: { icon: ReactNode; title: string; detail: string }) {
  return <section className="coming-soon"><span>{icon}</span><h1>{title}</h1><p>{detail}</p><small>真实状态：尚未接入</small></section>;
}

function PerceptionModeCard({
  mode,
  selected,
  title,
  detail,
  onSelect,
}: {
  mode: PerceptionMode;
  selected: boolean;
  title: string;
  detail: string;
  onSelect: (mode: PerceptionMode) => void;
}) {
  return (
    <button
      className={`perception-mode-card${selected ? " perception-mode-card--selected" : ""}`}
      type="button"
      aria-pressed={selected}
      onClick={() => onSelect(mode)}
    >
      <span className="perception-mode-card__radio" aria-hidden="true" />
      <strong>{title}</strong>
      <p>{detail}</p>
    </button>
  );
}
