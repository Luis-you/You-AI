import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  BookOpen,
  BrainCircuit,
  Database,
  Eye,
  Heart,
  Mic2,
  MousePointer2,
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

type SettingsPage = "home" | "models" | "interaction" | "perception" | "voice" | "memory" | "privacy";

const defaultProviderSettings: ProviderSettings = {
  routes: [
    { id: "chat", label: "文本对话", baseUrl: "https://api.xiaomimimo.com/v1", model: null, authMode: "api_key", hasApiKey: false, keySource: null },
    { id: "memory", label: "记忆提炼", baseUrl: "https://api.xiaomimimo.com/v1", model: null, authMode: "api_key", hasApiKey: false, keySource: null },
    { id: "code", label: "代码辅助", baseUrl: "https://api.xiaomimimo.com/v1", model: null, authMode: "api_key", hasApiKey: false, keySource: null },
    { id: "vision", label: "视觉理解", baseUrl: "https://api.xiaomimimo.com/v1", model: "mimo-v2.5", authMode: "api_key", hasApiKey: false, keySource: null },
    { id: "tts", label: "语音合成", baseUrl: "https://api.xiaomimimo.com/v1", model: "mimo-v2.5-tts", authMode: "api_key", hasApiKey: false, keySource: null },
    { id: "emotion", label: "情绪评估", baseUrl: "https://api.xiaomimimo.com/v1", model: null, authMode: "api_key", hasApiKey: false, keySource: null },
  ],
  persistenceWarning: null,
};

const navigation = [
  { id: "home", label: "阿洛娜", icon: Sparkles },
  { id: "models", label: "模型编队", icon: BrainCircuit },
  { id: "interaction", label: "桌面交互", icon: MousePointer2 },
  { id: "perception", label: "屏幕感知", icon: Eye },
  { id: "voice", label: "声音", icon: Volume2 },
  { id: "memory", label: "长期记忆", icon: Database },
  { id: "privacy", label: "隐私与数据", icon: ShieldCheck },
] as const;

export function SettingsWindow() {
  const nativeRuntime = isTauri();
  const [page, setPage] = useState<SettingsPage>("home");
  const [provider, setProvider] = useState<ProviderSettings>(defaultProviderSettings);
  const [isProviderLoading, setIsProviderLoading] = useState(true);
  const [modelSettingsError, setModelSettingsError] = useState<string | null>(null);
  const [interactionMessage, setInteractionMessage] = useState<string | null>(null);
  const [clickThrough, setClickThrough] = useState(false);
  const [audioSettings, setAudioSettings] = useState<AudioSettings>(defaultAudioSettings);
  const [audioInputs, setAudioInputs] = useState<AudioInputDevice[]>([]);
  const [audioMessage, setAudioMessage] = useState("正在读取声音设置…");
  const [isAudioLoading, setIsAudioLoading] = useState(false);
  const [perceptionSettings, setPerceptionSettings] = useState<PerceptionSettings>(defaultPerceptionSettings);
  const [perceptionMessage, setPerceptionMessage] = useState("正在读取屏幕感知设置…");
  const [isPerceptionLoading, setIsPerceptionLoading] = useState(false);
  const didLoadProvider = useRef(false);
  const didLoadAudio = useRef(false);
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

  useEffect(() => {
    if (didLoadProvider.current) return;
    didLoadProvider.current = true;

    if (!nativeRuntime) {
      setIsProviderLoading(false);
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
  }, [nativeRuntime]);

  useEffect(() => {
    if (didLoadAudio.current) return;
    didLoadAudio.current = true;

    if (!nativeRuntime) {
      setAudioMessage("浏览器预览无法保存声音设置");
      return;
    }

    void invoke<AudioSettings>("get_audio_settings")
      .then((settings) => {
        setAudioSettings(settings);
        if (settings.persistenceWarning) {
          setAudioMessage(settings.persistenceWarning);
        }
      })
      .catch(() => setAudioMessage("无法读取声音设置"));
    void refreshAudioInputs();
  }, [nativeRuntime, refreshAudioInputs]);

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

  const saveAudioSettings = async () => {
    if (!nativeRuntime) return;

    setIsAudioLoading(true);
    try {
      const saved = await invoke<AudioSettings>("save_audio_settings", {
        input: {
          microphoneEnabled: audioSettings.microphoneEnabled,
          inputDeviceId: audioSettings.inputDeviceId,
          recognitionLanguage: audioSettings.recognitionLanguage,
          ttsEnabled: audioSettings.ttsEnabled,
          ttsVoice: audioSettings.ttsVoice,
        },
      });
      setAudioSettings(saved);
      setAudioMessage("声音设置已保存；下一次按住说话或收到回复时立即生效。");
    } catch (error) {
      setAudioMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setIsAudioLoading(false);
    }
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
  const capabilityRows = [
    { name: "文本对话", ...chatRoute },
    { name: "记忆提炼", ...memoryRoute },
    { name: "代码辅助", ...codeRoute },
    { name: "视觉理解", model: visionRoute.model, state: "安全离散单帧", tone: visionRoute.model ? "ready" : "idle" },
    { name: "情绪评估", model: emotionRoute.model, state: emotionRoute.model ? "受控语义评估" : "未配置，保持中性", tone: emotionRoute.model ? "ready" : "idle", icon: Heart },
    {
      name: "语音合成",
      model: ttsRoute.model,
      state: audioSettings.ttsEnabled ? "回复播报已开启" : "可用，当前关闭",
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
            <span>ARONA&apos;S ROOM</span>
            <strong>阿洛娜的房间</strong>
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
        <p className="settings-nav__note">设置会随着能力实际落地逐步开放，不会把未验证功能伪装成可用。</p>
      </aside>

      <section className="settings-content">
        {page === "home" && (
          <>
            <header className="room-heading">
              <span className="room-heading__eyebrow">你好，老师。</span>
              <h1>这里是阿洛娜的私人房间。</h1>
              <p>让她在桌面上陪伴你，也让每项能力都清楚地由你决定。</p>
            </header>
            <div className="companion-card">
              <div className="companion-card__seal" aria-hidden="true"><BookOpen size={20} /></div>
              <div>
                <span>当前形象</span>
                <strong>阿洛娜 4.6</strong>
                <p>Live2D 已就绪 · 本地软注意力已启用</p>
              </div>
              <button type="button" onClick={() => setPage("models")}>查看能力编队</button>
            </div>
            <section className="capability-list" aria-label="能力状态">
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
              <span className="room-heading__eyebrow">模型不是一个开关</span>
              <h1>为不同能力安排不同模型。</h1>
              <p>对话、记忆提炼、代码、视觉和语音合成各自拥有独立的地址、鉴权和模型。一条连接不会再强加给所有能力。</p>
            </header>
            {modelSettingsError && <p className="routing-board__error" role="alert">{modelSettingsError}</p>}
            {isProviderLoading
              ? <p className="routing-board__error" aria-live="polite">正在读取模型路由…</p>
              : <ModelRoutingManager settings={provider} onSaved={(saved) => { setProvider(saved); setModelSettingsError(saved.persistenceWarning); }} />}
          </>
        )}

        {page === "interaction" && (
          <>
            <header className="room-heading room-heading--compact"><span className="room-heading__eyebrow">桌面交互</span><h1>陪伴，但不打扰。</h1><p>桌宠的操作优先级始终低于你的桌面操作。</p></header>
            <section className="preference-card">
              <div><strong>鼠标穿透</strong><p>开启后阿洛娜不会拦截鼠标点击；按 Ctrl+Shift+Y 可立即恢复交互。</p></div>
              <button className={`room-switch${clickThrough ? " room-switch--on" : ""}`} type="button" role="switch" aria-checked={clickThrough} onClick={toggleClickThrough}><span /></button>
            </section>
            {interactionMessage && <p className="voice-settings-note" role="alert">{interactionMessage}</p>}
          </>
        )}

        {page === "perception" && (
          <>
            <header className="room-heading room-heading--compact">
              <span className="room-heading__eyebrow">屏幕感知</span>
              <h1>只有你主动允许，她才会观察。</h1>
              <p>原图不落盘，只有通过本地安全检查的画面才会发送给视觉路由；辅助模式也不会持续上传视频。</p>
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
                <p>密码区域会在内存中遮罩；凭据、支付、私密聊天、远程桌面、浏览器及无法可靠过滤的窗口禁止上传。</p>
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
              <h1>听懂你，也让回复拥有声音。</h1>
              <p>录音只在按住说话时留在本机内存；回复播报由你主动开启，合成音频不会写入文件。</p>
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
                <p>开启后通过语音合成路由使用已验证的预置音色“冰糖”朗读完整回复；发送新消息或按住说话会立即停止。</p>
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
                <button className="room-primary-button" type="button" disabled={isAudioLoading} onClick={saveAudioSettings}>
                  保存声音设置
                </button>
              </div>
              <p className="voice-settings-note" aria-live="polite">{audioMessage}</p>
              <p className="voice-settings-footnote">首次授权前，系统可能不会显示设备名称；可先完成一次按住说话，再回来刷新设备。当前回复播报固定使用已验证的预置音色“冰糖”。</p>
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
