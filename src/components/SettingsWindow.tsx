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
import { type ReactNode, useCallback, useEffect, useState } from "react";

type ProviderSettings = {
  baseUrl: string;
  selectedModel: string | null;
  hasApiKey: boolean;
  keySource: "credential" | "environment" | null;
};

type ProviderModel = { id: string; ownedBy: string | null };
type SettingsPage = "home" | "models" | "interaction" | "perception" | "voice" | "privacy";

const defaultProviderSettings: ProviderSettings = {
  baseUrl: "https://api.xiaomimimo.com/v1",
  selectedModel: null,
  hasApiKey: false,
  keySource: null,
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

  const refreshModels = useCallback(async () => {
    if (!nativeRuntime) {
      setMessage("浏览器预览不会连接模型服务");
      return;
    }

    setIsLoading(true);
    try {
      const availableModels = await invoke<ProviderModel[]>("list_mimo_models");
      setModels(availableModels);
      setProvider((current) => ({
        ...current,
        selectedModel:
          current.selectedModel ??
          availableModels.find((model) => model.id === "mimo-v2.5")?.id ??
          availableModels[0]?.id ??
          null,
      }));
      setMessage(`已读取 ${availableModels.length} 个模型`);
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setIsLoading(false);
    }
  }, [nativeRuntime]);

  useEffect(() => {
    if (!nativeRuntime) {
      setMessage("浏览器预览模式");
      return;
    }

    void invoke<ProviderSettings>("get_provider_settings")
      .then((settings) => {
        setProvider(settings);
        setMessage(settings.hasApiKey ? "连接已配置，尚未读取模型" : "尚未保存模型服务密钥");
      })
      .catch(() => setMessage("无法读取模型设置"));
    void invoke<boolean>("get_click_through").then(setClickThrough);
  }, [nativeRuntime]);

  const saveProvider = async () => {
    if (!nativeRuntime) return;

    setIsLoading(true);
    try {
      const saved = await invoke<ProviderSettings>("save_provider_settings", {
        settings: {
          baseUrl: provider.baseUrl,
          apiKey: apiKeyInput || undefined,
          selectedModel: provider.selectedModel,
        },
      });
      setProvider(saved);
      setApiKeyInput("");
      setMessage("连接已保存到这台设备");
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

  const activeModel = provider.selectedModel ?? "尚未选择";
  const capabilityRows = [
    { name: "对话与代码", model: activeModel, state: provider.hasApiKey ? "可配置" : "等待连接", tone: provider.hasApiKey ? "ready" : "idle" },
    { name: "视觉理解", model: "mimo-v2.5 · 不读取屏幕", state: "图片输入已验证", tone: "ready" },
    { name: "语音合成", model: "mimo-v2.5-tts · 预置音色", state: "音频协议已验证", tone: "ready" },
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
              <p>当前仅 MiMo 完成模型列表验证。聊天、视觉和语音必须分别通过 smoke test 后才会真正启用。</p>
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
                <span aria-live="polite">{provider.keySource === "environment" ? "当前连接使用临时 Key；输入后保存才会写入 Windows 凭据管理器。" : message}</span>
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
            <section className="model-picker">
              <div>
                <strong>对话与代码默认模型</strong>
                <span>选择后点击“保存并读取模型”；能力验证完成后，路由会拆分保存。</span>
              </div>
              <select value={provider.selectedModel ?? ""} disabled={models.length === 0} onChange={(event) => setProvider((current) => ({ ...current, selectedModel: event.target.value || null }))}>
                <option value="">{models.length === 0 ? "先读取模型列表" : "选择模型"}</option>
                {models.map((model) => <option key={model.id} value={model.id}>{model.id}</option>)}
              </select>
              <button type="button" onClick={() => void refreshModels()} disabled={isLoading || !provider.hasApiKey}>刷新</button>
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

        {page === "perception" && <ComingSoon icon={<Eye size={22} />} title="屏幕感知正在打基础" detail="按需观察、敏感控件过滤、单窗口捕获和隐私提示会在 P0-008 验证通过后开放。默认始终关闭。" />}
        {page === "voice" && <ComingSoon icon={<Mic2 size={22} />} title="声音会是独立的能力链路" detail="本地 Whisper、MiMo TTS、打断与口型联动尚未实测。不会在验证前录音、上传音频或开启音色克隆。" />}
        {page === "privacy" && <ComingSoon icon={<ShieldCheck size={22} />} title="数据由你掌控" detail="API Key 已保存至 Windows 凭据管理器。记忆库、截图、音频、导出和删除管理将在 SQLite/SQLCipher PoC 完成后开放。" />}
      </section>
    </main>
  );
}

function ComingSoon({ icon, title, detail }: { icon: ReactNode; title: string; detail: string }) {
  return <section className="coming-soon"><span>{icon}</span><h1>{title}</h1><p>{detail}</p><small>真实状态：尚未接入</small></section>;
}
