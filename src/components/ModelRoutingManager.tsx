import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  Braces,
  Check,
  Eye,
  Hash,
  KeyRound,
  Mic2,
  RefreshCw,
  ScanSearch,
  ScrollText,
  Search,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";

export type ProviderAuthMode = "api_key" | "bearer" | "none";
export type ModelRouteId = "code" | "vision" | "tts" | "session_title";

export type ModelRoute = {
  id: ModelRouteId;
  label: string;
  baseUrl: string;
  model: string | null;
  authMode: ProviderAuthMode;
  hasApiKey: boolean;
  keySource: "credential" | "environment" | "legacy_mimo" | null;
};

export type ProviderSettings = {
  routes: ModelRoute[];
  persistenceWarning: string | null;
};

type ProviderModel = { id: string; ownedBy: string | null };

type RouteDraft = {
  baseUrl: string;
  model: string;
  authMode: ProviderAuthMode;
  apiKey: string;
};

type RouteDefinition = {
  id: ModelRouteId;
  detail: string;
  icon: typeof Braces;
};

const routeDefinitions: RouteDefinition[] = [
  { id: "code", detail: "对话、任务执行与代码修改。", icon: Braces },
  { id: "vision", detail: "按需理解经过本地过滤的画面。", icon: ScanSearch },
  { id: "tts", detail: "回复播报。", icon: Mic2 },
  { id: "session_title", detail: "新会话首轮后自动总结标题；未配置时回退 Agent 推理。", icon: Hash },
];

function createDraft(route: ModelRoute): RouteDraft {
  return {
    baseUrl: route.baseUrl,
    model: route.model ?? "",
    authMode: route.authMode,
    apiKey: "",
  };
}

function messageFrom(error: unknown) {
  return error instanceof Error ? error.message : String(error);
}

function credentialHint(route: ModelRoute) {
  switch (route.keySource) {
    case "credential":
      return "已保存；留空不修改";
    case "environment":
      return "来自环境变量；输入后保存至本机";
    case "legacy_mimo":
      return "使用 MiMo 凭据；保存后迁移至当前路由";
    default:
      return "输入 API Key";
  }
}

export function ModelRoutingManager({
  settings,
  onSaved,
}: {
  settings: ProviderSettings;
  onSaved: (settings: ProviderSettings) => void;
}) {
  const nativeRuntime = isTauri();
  const [drafts, setDrafts] = useState<Partial<Record<ModelRouteId, RouteDraft>>>({});
  const [models, setModels] = useState<Partial<Record<ModelRouteId, ProviderModel[]>>>({});
  const [modelSearch, setModelSearch] = useState<Partial<Record<ModelRouteId, string>>>({});
  const [message, setMessage] = useState<Partial<Record<ModelRouteId, string>>>({});
  const [loading, setLoading] = useState<Partial<Record<ModelRouteId, "fetch" | "save">>>({});

  useEffect(() => {
    setDrafts((current) => {
      const next = { ...current };
      for (const route of settings.routes) {
        if (!next[route.id]) next[route.id] = createDraft(route);
      }
      return next;
    });
  }, [settings.routes]);

  const routesById = useMemo(
    () => new Map(settings.routes.map((route) => [route.id, route])),
    [settings.routes],
  );

  const updateDraft = (routeId: ModelRouteId, patch: Partial<RouteDraft>) => {
    setDrafts((current) => ({
      ...current,
      [routeId]: { ...current[routeId]!, ...patch },
    }));
    if (patch.baseUrl !== undefined || patch.authMode !== undefined) {
      setModels((current) => ({ ...current, [routeId]: undefined }));
      setModelSearch((current) => ({ ...current, [routeId]: "" }));
    }
  };

  const fetchModels = async (route: ModelRoute) => {
    const draft = drafts[route.id];
    if (!draft || !nativeRuntime) {
      setMessage((current) => ({ ...current, [route.id]: "浏览器预览不会连接模型服务。" }));
      return;
    }

    setLoading((current) => ({ ...current, [route.id]: "fetch" }));
    try {
      const available = await invoke<ProviderModel[]>("list_provider_models", {
        input: {
          routeId: route.id,
          baseUrl: draft.baseUrl,
          authMode: draft.authMode,
          apiKey: draft.apiKey || undefined,
        },
      });
      setModels((current) => ({ ...current, [route.id]: available }));
      setModelSearch((current) => ({ ...current, [route.id]: "" }));
      setMessage((current) => ({
        ...current,
        [route.id]: available.length > 0 ? `已读取 ${available.length} 个模型。` : "服务返回了空模型列表；仍可手动填写模型 ID。",
      }));
    } catch (error) {
      setMessage((current) => ({
        ...current,
        [route.id]: `${messageFrom(error)} 你仍可直接填写模型 ID 并保存。`,
      }));
    } finally {
      setLoading((current) => ({ ...current, [route.id]: undefined }));
    }
  };

  const saveRoute = async (route: ModelRoute) => {
    const draft = drafts[route.id];
    if (!draft || !nativeRuntime) return;

    setLoading((current) => ({ ...current, [route.id]: "save" }));
    try {
      const saved = await invoke<ProviderSettings>("save_model_route", {
        input: {
          routeId: route.id,
          baseUrl: draft.baseUrl,
          authMode: draft.authMode,
          apiKey: draft.apiKey || undefined,
          model: draft.model || undefined,
        },
      });
      onSaved(saved);
      setDrafts((current) => ({
        ...current,
        [route.id]: { ...draft, apiKey: "" },
      }));
      setMessage((current) => ({ ...current, [route.id]: "已保存；下一次调用立即使用这条路由。" }));
    } catch (error) {
      setMessage((current) => ({ ...current, [route.id]: messageFrom(error) }));
    } finally {
      setLoading((current) => ({ ...current, [route.id]: undefined }));
    }
  };

  return (
    <section className="routing-board" aria-label="能力模型路由">
      <header className="routing-board__intro">
        <div>
          <span>服务配置</span>
          <h2>模型路由</h2>
        </div>
        <p>读取模型列表，或直接填写模型 ID。</p>
      </header>

      <div className="routing-board__routes">
        {routeDefinitions.map((definition) => {
          const route = routesById.get(definition.id);
          if (!route) return null;
          const draft = drafts[route.id] ?? createDraft(route);
          const routeModels = models[route.id];
          const search = modelSearch[route.id] ?? "";
          const normalizedSearch = search.trim().toLocaleLowerCase();
          const filteredModels = (routeModels ?? []).filter((model) =>
            !normalizedSearch
            || model.id.toLocaleLowerCase().includes(normalizedSearch)
            || model.ownedBy?.toLocaleLowerCase().includes(normalizedSearch),
          );
          const busy = loading[route.id];
          const Icon = definition.icon;

          return (
            <article className="routing-card" key={route.id}>
              <header className="routing-card__heading">
                <span className="routing-card__icon"><Icon size={17} aria-hidden="true" /></span>
                <div>
                  <strong>{route.label}</strong>
                  <p>{definition.detail}</p>
                </div>
                <em className="routing-card__state routing-card__state--ready">
                  已接入
                </em>
              </header>

              <div className="routing-card__grid">
                <label className="routing-card__wide">
                  <span>API Base URL</span>
                  <input
                    value={draft.baseUrl}
                    autoComplete="url"
                    placeholder="https://api.example.com/v1"
                    onChange={(event) => updateDraft(route.id, { baseUrl: event.target.value })}
                  />
                </label>
                <label>
                  <span>鉴权方式</span>
                  <select
                    value={draft.authMode}
                    onChange={(event) => updateDraft(route.id, { authMode: event.target.value as ProviderAuthMode })}
                  >
                    <option value="bearer">Bearer Token</option>
                    <option value="api_key">api-key Header</option>
                    <option value="none">不使用鉴权</option>
                  </select>
                </label>
                <label>
                  <span>模型 ID</span>
                  <input
                    value={draft.model}
                    placeholder="读取后选择，或手动填写"
                    onChange={(event) => updateDraft(route.id, { model: event.target.value })}
                  />
                </label>
                {draft.authMode !== "none" && (
                  <label className="routing-card__wide">
                    <span>API Key</span>
                    <div className="model-secret-input">
                      <KeyRound size={15} aria-hidden="true" />
                      <input
                        type="password"
                        value={draft.apiKey}
                        placeholder={credentialHint(route)}
                        autoComplete="off"
                        onChange={(event) => updateDraft(route.id, { apiKey: event.target.value })}
                      />
                    </div>
                  </label>
                )}
              </div>

              {routeModels && routeModels.length > 0 && (
                <section className="routing-model-browser" aria-label={`${route.label}可用模型`}>
                  <header className="routing-model-browser__toolbar">
                    <label>
                      <Search size={14} aria-hidden="true" />
                      <input
                        type="search"
                        value={search}
                        placeholder={`搜索 ${routeModels.length} 个模型`}
                        onChange={(event) => setModelSearch((current) => ({
                          ...current,
                          [route.id]: event.target.value,
                        }))}
                      />
                    </label>
                    <span>{filteredModels.length} / {routeModels.length}</span>
                  </header>
                  <div className="routing-model-browser__list" role="listbox" aria-label="模型列表">
                    {filteredModels.length > 0 ? filteredModels.map((model) => {
                      const selected = draft.model === model.id;
                      return (
                        <button
                          className={`routing-model-option${selected ? " routing-model-option--selected" : ""}`}
                          key={model.id}
                          type="button"
                          role="option"
                          aria-selected={selected}
                          onClick={() => {
                            updateDraft(route.id, { model: model.id });
                            setMessage((current) => ({
                              ...current,
                              [route.id]: `已选择 ${model.id}，保存后生效。`,
                            }));
                          }}
                        >
                          <span>
                            <strong title={model.id}>{model.id}</strong>
                            {model.ownedBy && <small>{model.ownedBy}</small>}
                          </span>
                          {selected && <Check size={15} aria-hidden="true" />}
                        </button>
                      );
                    }) : (
                      <p className="routing-model-browser__empty">没有匹配的模型。</p>
                    )}
                  </div>
                </section>
              )}

              <footer className="routing-card__footer">
                <div className="routing-card__actions">
                  <button className="room-secondary-button" type="button" disabled={busy !== undefined} onClick={() => void fetchModels(route)}>
                    <RefreshCw className={busy === "fetch" ? "spin" : undefined} size={15} aria-hidden="true" />
                    读取模型
                  </button>
                  <button className="room-primary-button" type="button" disabled={busy !== undefined} onClick={() => void saveRoute(route)}>
                    保存此路由
                  </button>
                </div>
                <p className="routing-card__message" aria-live="polite">
                  {message[route.id] ?? (route.hasApiKey ? "已配置连接。" : "尚未保存 API Key。")}
                </p>
              </footer>
            </article>
          );
        })}
      </div>

      <p className="routing-board__note"><Eye size={14} aria-hidden="true" /> “Agent 推理”同时用于日常对话和任务执行；视觉路由只接收通过本地安全检查的按需单帧。语音合成目前要求兼容 MiMo 的音频聊天响应格式。</p>
    </section>
  );
}

export type CustomInstructionsView = {
  instructions: string | null;
  persistenceWarning: string | null;
};

export function CustomInstructionsCard() {
  const nativeRuntime = isTauri();
  const [instructions, setInstructions] = useState("");
  const [savedValue, setSavedValue] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [warning, setWarning] = useState<string | null>(null);

  useEffect(() => {
    if (!nativeRuntime) {
      setLoading(false);
      return;
    }
    void (async () => {
      try {
        const view = await invoke<CustomInstructionsView>("get_custom_instructions");
        setInstructions(view.instructions ?? "");
        setSavedValue(view.instructions);
        setWarning(view.persistenceWarning);
      } catch (error) {
        setMessage(messageFrom(error));
      } finally {
        setLoading(false);
      }
    })();
  }, [nativeRuntime]);

  const dirty = instructions.trim() !== (savedValue ?? "").trim();

  const save = async () => {
    if (!nativeRuntime) return;
    setSaving(true);
    setMessage(null);
    try {
      const view = await invoke<CustomInstructionsView>("save_custom_instructions", {
        input: { instructions },
      });
      setInstructions(view.instructions ?? "");
      setSavedValue(view.instructions);
      setWarning(view.persistenceWarning);
      setMessage(view.instructions ? "已保存，下一次对话生效。" : "已清空，下一次对话生效。");
    } catch (error) {
      setMessage(messageFrom(error));
    } finally {
      setSaving(false);
    }
  };

  return (
    <section className="routing-board" aria-label="自定义指令">
      <header className="routing-board__intro">
        <div>
          <span>行为偏好</span>
          <h2>自定义指令</h2>
        </div>
        <p>作为阿洛娜人格层的补充注入每轮对话，不会覆盖安全规则。</p>
      </header>

      <article className="routing-card">
        <header className="routing-card__heading">
          <span className="routing-card__icon"><ScrollText size={17} aria-hidden="true" /></span>
          <div>
            <strong>附加指令</strong>
            <p>告诉阿洛娜你的称呼、回答风格或工作偏好；留空则不注入。</p>
          </div>
          <em className="routing-card__state routing-card__state--ready">
            {savedValue ? "已配置" : "未配置"}
          </em>
        </header>

        <div className="routing-card__grid">
          <label className="routing-card__wide">
            <span>指令内容（最多 2000 字）</span>
            <textarea
              className="custom-instructions-textarea"
              value={instructions}
              rows={3}
              maxLength={2000}
              placeholder={"例如：称呼我为老师；回答尽量简洁；写代码时优先使用 TypeScript。"}
              onChange={(event) => setInstructions(event.target.value)}
            />
          </label>
        </div>

        <footer className="routing-card__footer">
          <div className="routing-card__actions">
            <button
              className="room-primary-button"
              type="button"
              disabled={!nativeRuntime || saving || loading || !dirty}
              onClick={() => void save()}
            >
              {saving ? "保存中…" : "保存指令"}
            </button>
          </div>
          <p className="routing-card__message" aria-live="polite">
            {warning ?? message ?? (savedValue ? "已配置附加指令。" : "尚未配置附加指令。")}
          </p>
        </footer>
      </article>
    </section>
  );
}
