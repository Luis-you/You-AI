import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  BookOpen,
  BrainCircuit,
  Eye,
  KeyRound,
  Mic2,
  MousePointer2,
  RefreshCw,
  Server,
  ShieldCheck,
  Sparkles,
  Volume2,
} from "lucide-react";
import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";

type ProviderSettings = {
  baseUrl: string;
  chatModel: string | null;
  codeModel: string | null;
  visionModel: string | null;
  ttsModel: string | null;
  hasApiKey: boolean;
  keySource: "credential" | "environment" | null;
  persistenceWarning: string | null;
};

type ProviderModel = { id: string; ownedBy: string | null };
type SettingsPage = "home" | "models" | "interaction" | "perception" | "voice" | "privacy";
const textRouteModelIds = new Set(["mimo-v2.5", "mimo-v2.5-pro"]);

const defaultProviderSettings: ProviderSettings = {
  baseUrl: "https://api.xiaomimimo.com/v1",
  chatModel: null,
  codeModel: null,
  visionModel: "mimo-v2.5",
  ttsModel: "mimo-v2.5-tts",
  hasApiKey: false,
  keySource: null,
  persistenceWarning: null,
};

const navigation = [
  { id: "home", label: "阿洛娜", icon: Sparkles },
  { id: "models", label: "模型编队", icon: BrainCircuit },
  { id: "interaction", label: "桌面交互", icon: MousePointer2 },
  { id: "perception", label: "屏幕感知", icon: Eye },
  { id: "voice", label: "声音", icon: Volume2 },
  { id: "privacy", label: "隐私与数据", icon: ShieldCheck },
] as const;

export function SettingsWindow() {
  const nativeRuntime = isTauri();
  const [page, setPage] = useState<SettingsPage>("home");
  const [provider, setProvider] = useState<ProviderSettings>(defaultProviderSettings);
  const [models, setModels] = useState<ProviderModel[]>([]);
  const [apiKeyInput, setApiKeyInput] = useState("");
  const [message, setMessage] = useState("正在读取模型连接…");
  const [isLoading, setIsLoading] = useState(false);
  const [clickThrough, setClickThrough] = useState(false);
  const didLoadProvider = useRef(false);

  const refreshModels = useCallback(async () => {
    if (!nativeRuntime) {
      setMessage("浏览器预览不会连接模型服务");
      return;
    }

    setIsLoading(true);
    try {
      const availableModels = await invoke<ProviderModel[]>("list_mimo_models");
      setModels(availableModels);
      setMessage(`已读取 ${availableModels.length} 个模型`);
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setIsLoading(false);
    }
  }, [nativeRuntime]);

  useEffect(() => {
    if (didLoadProvider.current) return;
    didLoadProvider.current = true;

    if (!nativeRuntime) {
      setMessage("浏览器预览模式");
      return;
    }

    void invoke<ProviderSettings>("get_provider_settings")
      .then((settings) => {
        setProvider(settings);
        if (settings.persistenceWarning) {
          setMessage(settings.persistenceWarning);
        } else {
          setMessage(settings.hasApiKey ? "连接已配置，尚未读取模型" : "尚未保存模型服务密钥");
        }
        if (settings.hasApiKey) void refreshModels();
      })
      .catch(() => setMessage("无法读取模型设置"));
    void invoke<boolean>("get_click_through").then(setClickThrough);
  }, [nativeRuntime, refreshModels]);

  const saveProvider = async () => {
    if (!nativeRuntime) return;

    setIsLoading(true);
    try {
      const saved = await invoke<ProviderSettings>("save_provider_settings", {
        settings: {
          baseUrl: provider.baseUrl,
          apiKey: apiKeyInput || undefined,
          chatModel: provider.chatModel,
          codeModel: provider.codeModel,
          visionModel: provider.visionModel,
          ttsModel: provider.ttsModel,
        },
      });
      setProvider(saved);
      setApiKeyInput("");
      setMessage("连接已保存；服务地址和默认模型将在重启后自动恢复");
      await refreshModels();
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setIsLoading(false);
    }
  };

  const toggleClickThrough = async () => {
    if (!nativeRuntime) return;

    try {
      const enabled = await invoke<boolean>("set_click_through", { enabled: !clickThrough });
      setClickThrough(enabled);
    } catch {
      setMessage("鼠标穿透切换失败");
    }
  };

  const routeState = (model: string | null) =>
    provider.hasApiKey && model
      ? { state: "路由已选择", tone: "pending" }
      : { state: "等待连接", tone: "idle" };
  const textModels = models.filter((model) => textRouteModelIds.has(model.id));
  const capabilityRows = [
    { name: "文本对话", model: provider.chatModel ?? "尚未选择", ...routeState(provider.chatModel) },
    { name: "代码辅助", model: provider.codeModel ?? "尚未选择", ...routeState(provider.codeModel) },
    { name: "视觉理解", model: provider.visionModel ?? "尚未选择", state: "图片输入已验证", tone: "ready" },
    { name: "语音合成", model: provider.ttsModel ?? "尚未选择", state: "音频协议已验证", tone: "ready" },
    { name: "语音识别", model: "Whisper.cpp（本地）", state: "未安装", tone: "idle" },
    { name: "长期记忆", model: "BGE-M3 + SQLite", state: "未接入", tone: "idle" },
  ];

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
              <p>MiMo 的文本、图片输入和语音合成协议已验证；正式对话与音频播放仍需后续能力链路接入。</p>
            </header>
            <section className="model-provider-card">
              <div className="model-provider-card__heading">
                <span className="model-provider-card__icon"><Server size={18} aria-hidden="true" /></span>
                <div>
                  <strong>MiMo</strong>
                  <span>{provider.hasApiKey ? "已连接到此设备" : "尚未连接"}</span>
                </div>
                <em>{provider.hasApiKey ? "主 Provider" : "待配置"}</em>
              </div>
              <div className="model-provider-card__fields">
                <label>
                  <span>服务地址</span>
                  <input value={provider.baseUrl} onChange={(event) => setProvider((current) => ({ ...current, baseUrl: event.target.value }))} autoComplete="url" />
                </label>
                <label>
                  <span>API Key</span>
                  <div className="model-secret-input">
                    <KeyRound size={15} aria-hidden="true" />
                    <input
                      type="password"
                      value={apiKeyInput}
                      onChange={(event) => setApiKeyInput(event.target.value)}
                      placeholder={provider.keySource === "credential" ? "已保存；留空则不修改" : "输入 MiMo API Key"}
                      autoComplete="off"
                    />
                  </div>
                </label>
              </div>
              <div className="model-provider-card__actions">
                <button className="room-primary-button" type="button" onClick={saveProvider} disabled={isLoading}>
                  <RefreshCw className={isLoading ? "spin" : undefined} size={16} aria-hidden="true" />
                  保存并读取模型
                </button>
                <span aria-live="polite">
                  {message}
                  {provider.keySource === "environment" && " · 当前使用临时 Key，输入后保存才会写入 Windows 凭据管理器。"}
                </span>
              </div>
            </section>
            <section className="route-grid" aria-label="能力路由">
              {capabilityRows.map((item) => (
                <article className="route-card" key={item.name}>
                  <span>{item.name}</span>
                  <strong>{item.model}</strong>
                  <em className={`route-card__state route-card__state--${item.tone}`}>{item.state}</em>
                </article>
              ))}
            </section>
            <section className="model-route-editor" aria-label="模型路由设置">
              <ModelRoutePicker
                title="文本对话"
                detail="负责日常聊天和上下文回复。"
                value={provider.chatModel}
                models={textModels}
                onChange={(chatModel) => setProvider((current) => ({ ...current, chatModel }))}
              />
              <ModelRoutePicker
                title="代码辅助"
                detail="独立保存，代码链路接入后使用。"
                value={provider.codeModel}
                models={textModels}
                onChange={(codeModel) => setProvider((current) => ({ ...current, codeModel }))}
              />
              <ModelRoutePicker
                title="视觉理解"
                detail="当前只开放已通过图片输入验证的模型。"
                value={provider.visionModel}
                models={models.filter((model) => model.id === "mimo-v2.5")}
                onChange={(visionModel) => setProvider((current) => ({ ...current, visionModel }))}
              />
              <ModelRoutePicker
                title="语音合成"
                detail="当前只开放已验证的预置音色 TTS。"
                value={provider.ttsModel}
                models={models.filter((model) => model.id === "mimo-v2.5-tts")}
                onChange={(ttsModel) => setProvider((current) => ({ ...current, ttsModel }))}
              />
            </section>
          </>
        )}

        {page === "interaction" && (
          <>
            <header className="room-heading room-heading--compact"><span className="room-heading__eyebrow">桌面交互</span><h1>陪伴，但不打扰。</h1><p>桌宠的操作优先级始终低于你的桌面操作。</p></header>
            <section className="preference-card">
              <div><strong>鼠标穿透</strong><p>开启后阿洛娜不会拦截鼠标点击；按 Ctrl+Shift+Y 可立即恢复交互。</p></div>
              <button className={`room-switch${clickThrough ? " room-switch--on" : ""}`} type="button" role="switch" aria-checked={clickThrough} onClick={toggleClickThrough}><span /></button>
            </section>
          </>
        )}

        {page === "perception" && <ComingSoon icon={<Eye size={22} />} title="屏幕感知等待正式接入" detail="单窗口捕获、DPI 坐标和密码控件过滤已验证；按需观察与隐私提示将在阶段 4 接入，默认保持关闭。" />}
        {page === "voice" && <ComingSoon icon={<Mic2 size={22} />} title="声音会是独立的能力链路" detail="Whisper GPU 转写和 MiMo TTS 协议已验证；录音、播放、打断与口型联动将在阶段 2 接入。" />}
        {page === "privacy" && <ComingSoon icon={<ShieldCheck size={22} />} title="数据由你掌控" detail="API Key 使用 Windows 凭据管理器，会话存储已启用 SQLCipher；记忆、截图、音频、导出和删除管理尚未接入。" />}
      </section>
    </main>
  );
}

function ComingSoon({ icon, title, detail }: { icon: ReactNode; title: string; detail: string }) {
  return <section className="coming-soon"><span>{icon}</span><h1>{title}</h1><p>{detail}</p><small>真实状态：尚未接入</small></section>;
}

function ModelRoutePicker({
  title,
  detail,
  value,
  models,
  onChange,
}: {
  title: string;
  detail: string;
  value: string | null;
  models: ProviderModel[];
  onChange: (model: string | null) => void;
}) {
  const options = value && !models.some((model) => model.id === value)
    ? [{ id: value, ownedBy: null }, ...models]
    : models;

  return (
    <div className="model-picker">
      <div>
        <strong>{title}</strong>
        <span>{detail}</span>
      </div>
      <select value={value ?? ""} disabled={models.length === 0} onChange={(event) => onChange(event.target.value || null)}>
        <option value="">{models.length === 0 ? "先读取模型列表" : "选择模型"}</option>
        {options.map((model) => <option key={model.id} value={model.id}>{model.id}</option>)}
      </select>
    </div>
  );
}
