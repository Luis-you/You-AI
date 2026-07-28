import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  BotMessageSquare,
  Braces,
  Check,
  Eye,
  Heart,
  KeyRound,
  Mic2,
  RefreshCw,
  ScanSearch,
  Search,
  Sparkles,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";

export type ProviderAuthMode = "api_key" | "bearer" | "none";
export type ModelRouteId = "chat" | "memory" | "code" | "vision" | "tts" | "emotion";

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
  icon: typeof BotMessageSquare;
  state: "已接入" | "待接入" | "本地能力";
};

const routeDefinitions: RouteDefinition[] = [
  { id: "chat", detail: "负责日常对话与流式回复。", icon: BotMessageSquare, state: "已接入" },
  { id: "memory", detail: "只提炼明确、长期且非敏感的事实。", icon: Sparkles, state: "已接入" },
  { id: "code", detail: "为代码辅助预先指定专属模型。", icon: Braces, state: "待接入" },
  { id: "vision", detail: "负责经过本地过滤的按需单帧理解。", icon: ScanSearch, state: "已接入" },
  { id: "tts", detail: "回复播报使用独立模型与连接。", icon: Mic2, state: "已接入" },
  { id: "emotion", detail: "后台评估阿洛娜自身回复；只接受受控情绪枚举。", icon: Heart, state: "已接入" },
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
      return "已安全保存；留空则不修改";
    case "environment":
      return "当前来自环境变量；输入后可保存到此设备";
    case "legacy_mimo":
      return "正在使用原 MiMo 凭据；保存后将迁移到此路由";
    default:
      return "输入此能力专用 API Key";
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
          <span>能力接线板</span>
          <h2>每项能力，走自己的路。</h2>
        </div>
        <p>填写 OpenAI 兼容 API Base URL。读取模型会使用当前卡片中的未保存输入；列表不可用时，直接填写模型 ID 也能保存。</p>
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
                <em className={`routing-card__state routing-card__state--${definition.state === "已接入" ? "ready" : "planned"}`}>
                  {definition.state}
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
                      <p className="routing-model-browser__empty">没有匹配的模型，清空搜索词后可查看全部。</p>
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

      <p className="routing-board__note"><Eye size={14} aria-hidden="true" /> 视觉路由只接收通过本地安全检查的按需单帧；情绪评估只读取阿洛娜已生成的回复，未配置时保持中性。代码执行链路尚未开放，语音合成目前要求兼容 MiMo 的音频聊天响应格式。</p>
    </section>
  );
}
