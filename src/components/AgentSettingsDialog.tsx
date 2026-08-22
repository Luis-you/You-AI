import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { BookOpen, Check, ChevronDown, Clock3, Code2, FolderOpen, Gamepad2, Globe, MessageCircle, Pause, Play, Plug, Plus, RefreshCw, ShieldCheck, Trash2, X } from "lucide-react";
import { useEffect, useState } from "react";
import {
  createCronJob,
  deleteCronJob,
  listCronJobs,
  parseCronSchedule,
  setCronEnabled,
  type CronJob,
} from "../hermes/cronClient";
import {
  chooseSkillFolder,
  deleteSkill,
  importSkill,
  listSkills,
  setSkillEnabled,
  type SkillPackage,
} from "../hermes/skillClient";
import {
  addMcpServer,
  deleteMcpServer,
  listMcpServers,
  setMcpEnabled,
  type McpServerConfig,
} from "../hermes/mcpClient";

type ActionDirectory = { directory: string | null };
type AgentPermissions = { commandMode: "ask" | "yolo" };
type CodexSettings = { enabled: boolean; executable: string | null; model: string | null; effort: string | null };
type WeChatSettings = {
  enabled: boolean;
  ownerUserId: string | null;
  hasCredentials: boolean;
  online: boolean;
  status: string | null;
};
type WeChatLoginState = { status: string; qrDataUrl: string | null; error: string | null };
type MinecraftSettings = { enabled: boolean; nodePath: string | null; botName: string | null; connected: boolean };

type Props = { open: boolean; onClose: () => void };

function failure(error: unknown) {
  return error instanceof Error ? error.message : String(error || "操作未完成，请稍后重试。");
}

function cronScheduleDisplay(job: CronJob): string {
  if (job.scheduleKind === "interval") {
    const seconds = Number(job.scheduleValue);
    if (seconds >= 86400 && seconds % 86400 === 0) return `每 ${seconds / 86400} 天`;
    if (seconds >= 3600 && seconds % 3600 === 0) return `每 ${seconds / 3600} 小时`;
    if (seconds >= 60 && seconds % 60 === 0) return `每 ${seconds / 60} 分钟`;
    return `每 ${seconds} 秒`;
  }
  if (job.scheduleKind === "daily") return `每天 ${job.scheduleValue}`;
  return `一次性 ${job.scheduleValue.replace("T", " ")}`;
}

function cronPaused(job: CronJob) {
  return !job.enabled;
}

// 命令行参数解析：支持双引号包裹的含空格参数（Windows 路径常态）。
function splitArgs(input: string): string[] {
  const result: string[] = [];
  const pattern = /"([^"]*)"|(\S+)/g;
  let match: RegExpExecArray | null;
  while ((match = pattern.exec(input)) !== null) {
    result.push(match[1] ?? match[2]);
  }
  return result;
}

export function AgentSettingsDialog({ open, onClose }: Props) {
  const [workspace, setWorkspace] = useState("");
  const [commandMode, setCommandMode] = useState<"ask" | "yolo">("ask");
  const [cronJobs, setCronJobs] = useState<CronJob[]>([]);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [cronEditorOpen, setCronEditorOpen] = useState(false);
  const [cronName, setCronName] = useState("");
  const [cronPrompt, setCronPrompt] = useState("");
  const [cronSchedule, setCronSchedule] = useState("every 30m");
  const [removeCronCandidate, setRemoveCronCandidate] = useState<CronJob | null>(null);
  const [skills, setSkills] = useState<SkillPackage[]>([]);
  const [removeSkillCandidate, setRemoveSkillCandidate] = useState<SkillPackage | null>(null);
  const [mcpServers, setMcpServers] = useState<McpServerConfig[]>([]);
  const [mcpEditorOpen, setMcpEditorOpen] = useState(false);
  const [mcpName, setMcpName] = useState("");
  const [mcpTransport, setMcpTransport] = useState<"stdio" | "http">("stdio");
  const [mcpCommand, setMcpCommand] = useState("");
  const [mcpArgs, setMcpArgs] = useState("");
  const [mcpUrl, setMcpUrl] = useState("");
  const [removeMcpCandidate, setRemoveMcpCandidate] = useState<McpServerConfig | null>(null);
  const [tavilyKeyMasked, setTavilyKeyMasked] = useState<string | null>(null);
  const [tavilyKeyDraft, setTavilyKeyDraft] = useState("");
  const [codexEnabled, setCodexEnabled] = useState(false);
  const [codexExecutable, setCodexExecutable] = useState("");
  const [codexModel, setCodexModel] = useState("");
  const [codexEffort, setCodexEffort] = useState("");
  const [wechat, setWechat] = useState<WeChatSettings | null>(null);
  const [wechatQr, setWechatQr] = useState<string | null>(null);
  const [wechatLoginStatus, setWechatLoginStatus] = useState<string | null>(null);
  const [minecraftEnabled, setMinecraftEnabled] = useState(false);
  const [minecraftNodePath, setMinecraftNodePath] = useState("");
  const [minecraftBotName, setMinecraftBotName] = useState("");
  const [minecraftConnected, setMinecraftConnected] = useState(false);

  const load = async () => {
    setLoading(true);
    setError(null);
    // 各区块独立加载：单个失败不拖垮整个设置页（Promise.allSettled）。
    const [directoryResult, permissionsResult, cronResult, skillsResult, mcpResult, tavilyResult, codexResult, wechatResult, minecraftResult] = await Promise.allSettled([
      invoke<ActionDirectory>("get_action_directory"),
      invoke<AgentPermissions>("get_agent_permissions"),
      listCronJobs(),
      listSkills(),
      listMcpServers(),
      invoke<string | null>("get_tavily_api_key"),
      invoke<CodexSettings>("get_codex_settings"),
      invoke<WeChatSettings>("get_wechat_settings"),
      invoke<MinecraftSettings>("get_minecraft_settings"),
    ]);
    if (directoryResult.status === "fulfilled") setWorkspace(directoryResult.value.directory ?? "");
    else setError(failure(directoryResult.reason));
    if (permissionsResult.status === "fulfilled") setCommandMode(permissionsResult.value.commandMode);
    else setError(failure(permissionsResult.reason));
    if (cronResult.status === "fulfilled") setCronJobs(cronResult.value);
    else setError(failure(cronResult.reason));
    if (skillsResult.status === "fulfilled") setSkills(skillsResult.value);
    else setError(failure(skillsResult.reason));
    if (mcpResult.status === "fulfilled") setMcpServers(mcpResult.value);
    else setError(failure(mcpResult.reason));
    if (tavilyResult.status === "fulfilled") setTavilyKeyMasked(tavilyResult.value);
    else setError(failure(tavilyResult.reason));
    if (codexResult.status === "fulfilled") {
      setCodexEnabled(codexResult.value.enabled);
      setCodexExecutable(codexResult.value.executable ?? "");
      setCodexModel(codexResult.value.model ?? "");
      setCodexEffort(codexResult.value.effort ?? "");
    } else setError(failure(codexResult.reason));
    if (wechatResult.status === "fulfilled") setWechat(wechatResult.value);
    else setError(failure(wechatResult.reason));
    if (minecraftResult.status === "fulfilled") {
      setMinecraftEnabled(minecraftResult.value.enabled);
      setMinecraftNodePath(minecraftResult.value.nodePath ?? "");
      setMinecraftBotName(minecraftResult.value.botName ?? "");
      setMinecraftConnected(minecraftResult.value.connected);
    } else setError(failure(minecraftResult.reason));
    setLoading(false);
  };

  const saveMinecraft = async (enabled: boolean) => {
    setSaving(true);
    setError(null);
    try {
      const saved = await invoke<MinecraftSettings>("save_minecraft_settings", {
        input: {
          enabled,
          nodePath: minecraftNodePath.trim() || null,
          botName: minecraftBotName.trim() || null,
        },
      });
      setMinecraftEnabled(saved.enabled);
      setMinecraftConnected(saved.connected);
      setMessage(enabled ? "Minecraft 化身已启用。对阿洛娜说「进我的世界」即可。" : "Minecraft 化身已关闭。");
    } catch (saveError) {
      setError(failure(saveError));
    } finally {
      setSaving(false);
    }
  };

  // 微信扫码登录进度事件：设置页打开期间订阅。
  useEffect(() => {
    if (!open) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    // Bot 在线状态变化（掉线/凭证失效）实时反映到设置页，不再只靠重开刷新。
    void listen<{ status: string }>("wechat-status", ({ payload }) => {
      if (disposed) return;
      setWechat((current) => (current ? { ...current, online: payload.status === "online", status: payload.status } : current));
    }).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [open]);

  // 微信扫码登录进度事件：设置页打开期间订阅。
  useEffect(() => {
    if (!open) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen<WeChatLoginState>("wechat-login-state", ({ payload }) => {
      if (disposed) return;
      setWechatLoginStatus(payload.status);
      if (payload.qrDataUrl) setWechatQr(payload.qrDataUrl);
      if (payload.status === "confirmed") {
        setWechatQr(null);
        setMessage("微信登录成功！开启通道即可上线。");
        void invoke<WeChatSettings>("get_wechat_settings").then(setWechat).catch(() => {});
      }
      if (payload.error) setError(payload.error);
    }).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [open]);

  const startWechatLogin = async () => {
    setError(null);
    setWechatLoginStatus("pending");
    setWechatQr(null);
    try {
      await invoke("wechat_login_start");
    } catch (loginError) {
      setError(failure(loginError));
      setWechatLoginStatus(null);
    }
  };

  const toggleWechat = async (enabled: boolean) => {
    setSaving(true);
    setError(null);
    try {
      const saved = await invoke<WeChatSettings>("save_wechat_settings", { input: { enabled } });
      setWechat(saved);
      setMessage(enabled ? "微信通道已开启，Bot 上线中。" : "微信通道已关闭。");
    } catch (saveError) {
      setError(failure(saveError));
    } finally {
      setSaving(false);
    }
  };

  const unpairWechat = async () => {
    setSaving(true);
    setError(null);
    try {
      const saved = await invoke<WeChatSettings>("wechat_unpair");
      setWechat(saved);
      setMessage("已解除微信绑定并清除登录凭据。");
    } catch (unpairError) {
      setError(failure(unpairError));
    } finally {
      setSaving(false);
    }
  };

  useEffect(() => {
    if (open) void load();
  }, [open]);

  const chooseWorkspace = async () => {
    setError(null);
    const selected = await invoke<string | null>("select_agent_workspace_folder").catch((selectError) => {
      setError(failure(selectError));
      return null;
    });
    if (!selected) return;
    setSaving(true);
    try {
      const saved = await invoke<ActionDirectory>("save_action_directory", { input: { directory: selected } });
      setWorkspace(saved.directory ?? "");
      setMessage("默认工作目录已更新。");
    } catch (saveError) {
      setError(failure(saveError));
    } finally {
      setSaving(false);
    }
  };

  const saveApprovalMode = async (mode: "ask" | "yolo") => {
    setSaving(true);
    setError(null);
    try {
      await invoke("save_agent_permissions", { input: { commandMode: mode } });
      setCommandMode(mode);
      setMessage(mode === "yolo" ? "已切换为「全部允许」：本机命令不再逐次确认。" : "已切换为「逐次确认」。");
    } catch (saveError) {
      setError(failure(saveError));
    } finally {
      setSaving(false);
    }
  };

  const reloadCron = async () => {
    setSaving(true);
    setError(null);
    try {
      setCronJobs(await listCronJobs());
    } catch (reloadError) {
      setError(failure(reloadError));
    } finally {
      setSaving(false);
    }
  };

  const addCron = async () => {
    const prompt = cronPrompt.trim();
    const scheduleText = cronSchedule.trim();
    if (!prompt || !scheduleText) {
      setError("请填写任务内容和执行时间。");
      return;
    }
    const schedule = parseCronSchedule(scheduleText);
    if (!schedule) {
      setError("无法识别执行时间，请用「every 30m」「每天 09:00」或「once at 2026-08-05 14:00」格式。");
      return;
    }
    setSaving(true);
    setError(null);
    try {
      await createCronJob({
        name: cronName.trim() || undefined,
        prompt,
        scheduleKind: schedule.kind,
        scheduleValue: schedule.value,
      });
      setCronEditorOpen(false);
      setCronName("");
      setCronPrompt("");
      setCronSchedule("every 30m");
      setCronJobs(await listCronJobs());
      setMessage("定时任务已创建，到点会自动提醒。");
    } catch (addError) {
      setError(failure(addError));
    } finally {
      setSaving(false);
    }
  };

  const toggleCron = async (job: CronJob) => {
    setSaving(true);
    setError(null);
    try {
      await setCronEnabled(job.id, !cronPaused(job));
      setCronJobs(await listCronJobs());
    } catch (toggleError) {
      setError(failure(toggleError));
    } finally {
      setSaving(false);
    }
  };

  const removeCron = async () => {
    if (!removeCronCandidate) return;
    setSaving(true);
    setError(null);
    try {
      await deleteCronJob(removeCronCandidate.id);
      setRemoveCronCandidate(null);
      setCronJobs(await listCronJobs());
      setMessage("定时任务已删除。");
    } catch (removeError) {
      setError(failure(removeError));
    } finally {
      setSaving(false);
    }
  };

  const toggleSkill = async (skill: SkillPackage) => {
    setSaving(true);
    setError(null);
    try {
      setSkills(await setSkillEnabled(skill.name, !skill.enabled));
      setMessage(skill.enabled ? `技能「${skill.name}」已停用。` : `技能「${skill.name}」已启用，下一轮对话生效。`);
    } catch (toggleError) {
      setError(failure(toggleError));
    } finally {
      setSaving(false);
    }
  };

  const importSkillFromFolder = async () => {
    setSaving(true);
    setError(null);
    try {
      const source = await chooseSkillFolder();
      if (!source) return;
      setSkills(await importSkill(source));
      setMessage("技能已导入。");
    } catch (importError) {
      setError(failure(importError));
    } finally {
      setSaving(false);
    }
  };

  const removeSkill = async () => {
    if (!removeSkillCandidate) return;
    setSaving(true);
    setError(null);
    try {
      setSkills(await deleteSkill(removeSkillCandidate.name));
      setRemoveSkillCandidate(null);
      setMessage("技能已删除。");
    } catch (removeError) {
      setError(failure(removeError));
    } finally {
      setSaving(false);
    }
  };

  const addMcp = async () => {
    const name = mcpName.trim();
    if (!name) {
      setError("请填写 MCP 服务器名称。");
      return;
    }
    if (mcpTransport === "stdio" && !mcpCommand.trim()) {
      setError("stdio 服务器需要启动命令（如 npx、node）。");
      return;
    }
    if (mcpTransport === "http" && !mcpUrl.trim()) {
      setError("http 服务器需要服务地址。");
      return;
    }
    setSaving(true);
    setError(null);
    try {
      const config: McpServerConfig = {
        name,
        transportKind: mcpTransport,
        command: mcpTransport === "stdio" ? mcpCommand.trim() : null,
        args: mcpTransport === "stdio" ? splitArgs(mcpArgs) : [],
        url: mcpTransport === "http" ? mcpUrl.trim() : null,
        enabled: true,
      };
      setMcpServers(await addMcpServer(config));
      setMcpEditorOpen(false);
      setMcpName("");
      setMcpCommand("");
      setMcpArgs("");
      setMcpUrl("");
      setMessage("MCP 服务器已添加，下一轮对话生效。");
    } catch (addError) {
      setError(failure(addError));
    } finally {
      setSaving(false);
    }
  };

  const toggleMcp = async (server: McpServerConfig) => {
    setSaving(true);
    setError(null);
    try {
      setMcpServers(await setMcpEnabled(server.name, !server.enabled));
    } catch (toggleError) {
      setError(failure(toggleError));
    } finally {
      setSaving(false);
    }
  };

  const removeMcp = async () => {
    if (!removeMcpCandidate) return;
    setSaving(true);
    setError(null);
    try {
      setMcpServers(await deleteMcpServer(removeMcpCandidate.name));
      setRemoveMcpCandidate(null);
      setMessage("MCP 服务器已删除。");
    } catch (removeError) {
      setError(failure(removeError));
    } finally {
      setSaving(false);
    }
  };

  const saveTavilyKey = async () => {
    setSaving(true);
    setError(null);
    try {
      const masked = await invoke<string | null>("save_tavily_api_key", {
        input: { apiKey: tavilyKeyDraft.trim() || null },
      });
      setTavilyKeyMasked(masked);
      setTavilyKeyDraft("");
      setMessage(tavilyKeyDraft.trim() ? "Tavily API Key 已保存，下一轮对话生效。" : "Tavily API Key 已清除。");
    } catch (saveError) {
      setError(failure(saveError));
    } finally {
      setSaving(false);
    }
  };

  const saveCodex = async (enabled: boolean) => {
    setSaving(true);
    setError(null);
    try {
      const saved = await invoke<CodexSettings>("save_codex_settings", {
        input: {
          enabled,
          executable: codexExecutable.trim() || null,
          model: codexModel.trim() || null,
          effort: codexEffort.trim() || null,
        },
      });
      setCodexEnabled(saved.enabled);
      setMessage(enabled
        ? "Codex 委派已开启：阿洛娜可把编码任务交给本机 Codex 执行（下一轮对话生效）。"
        : "Codex 委派已关闭（下一轮对话生效）。");
    } catch (saveError) {
      setError(failure(saveError));
    } finally {
      setSaving(false);
    }
  };

  if (!open) return null;return (
    <div className="agent-settings-backdrop" role="presentation" onMouseDown={(event) => event.currentTarget === event.target && onClose()}>
      <section className="agent-settings-dialog" role="dialog" aria-modal="true" aria-labelledby="agent-settings-title">
        <header className="agent-settings-dialog__header">
          <div><span className="eyebrow">YOU AI AGENT</span><h2 id="agent-settings-title">对话设置</h2></div>
          <button type="button" className="agent-settings-close" onClick={onClose} aria-label="关闭对话设置"><X size={18} /></button>
        </header>
        <p className="agent-settings-intro">这些选项直接影响阿洛娜在当前电脑上的行动方式。</p>
        {error && <p className="agent-settings-notice agent-settings-notice--error" role="alert">{error}</p>}
        {message && <p className="agent-settings-notice">{message}</p>}
        {loading ? <p className="agent-settings-loading">正在读取配置…</p> : <div className="agent-settings-scroll">
          <section className="agent-settings-section">
            <div className="agent-settings-section__title"><FolderOpen size={16} /><div><h3>默认工作目录</h3><p>新对话会从这里开始；Agent 可在任务需要时访问其它路径。</p></div></div>
            <div className="agent-settings-path"><code title={workspace}>{workspace || "尚未选择"}</code><button type="button" disabled={saving} onClick={() => void chooseWorkspace()}>选择文件夹</button></div>
          </section>
          <section className="agent-settings-section">
            <div className="agent-settings-section__title"><ShieldCheck size={16} /><div><h3>命令审批</h3><p>决定 Agent 执行本机命令前是否等待你的确认。</p></div></div>
            <div className="agent-settings-choice-row">
              <button type="button" className={commandMode === "ask" ? "agent-choice agent-choice--active" : "agent-choice"} disabled={saving} onClick={() => void saveApprovalMode("ask")}><Check size={14} />逐次确认</button>
              <button type="button" className={commandMode === "yolo" ? "agent-choice agent-choice--danger agent-choice--active" : "agent-choice agent-choice--danger"} disabled={saving} onClick={() => void saveApprovalMode("yolo")}>全部允许</button>
            </div>
          </section>
          <section className="agent-settings-section">
            <div className="agent-settings-section__title"><BookOpen size={16} /><div><h3>技能（Skills）</h3><p>本地技能包：启用后注册为可调用工具（工具名=技能名），阿洛娜在匹配场景会主动调用执行。</p></div></div>            <div className="agent-cron-list">{skills.length === 0 ? <p>还没有技能。从包含 SKILL.md 的文件夹导入。</p> : skills.map((skill) => (
              <div key={skill.name} className="agent-cron-item">
                <article className="agent-cron-row">
                  <span className={skill.enabled ? "agent-mcp-status" : "agent-mcp-status agent-mcp-status--off"} />
                  <div>
                    <strong>{skill.name}<small className="agent-skill-version"> v{skill.version}</small></strong>
                    <small>{skill.description || "无描述"}</small>
                  </div>
                  <button type="button" className="agent-cron-run" disabled={saving} onClick={() => void toggleSkill(skill)} title={skill.enabled ? "停用" : "启用"} aria-label={`${skill.enabled ? "停用" : "启用"} ${skill.name}`}>{skill.enabled ? <Pause size={13} /> : <Play size={13} />}</button>
                  <button type="button" className="agent-mcp-delete" disabled={saving} onClick={() => setRemoveSkillCandidate(skill)} aria-label={`删除 ${skill.name}`}><Trash2 size={14} /></button>
                </article>
              </div>
            ))}</div>
            <button type="button" className="agent-mcp-add" disabled={saving} onClick={() => void importSkillFromFolder()}><Plus size={15} />导入技能文件夹</button>
          </section>
          <section className="agent-settings-section">
            <div className="agent-settings-section__title"><Plug size={16} /><div><h3>MCP 服务器</h3><p>接入外部 MCP 服务，其工具会与内置工具一起供阿洛娜调用。</p></div></div>
            <div className="agent-cron-list">{mcpServers.length === 0 ? <p>还没有 MCP 服务器。支持 stdio（本机命令）与 http（远程服务）。</p> : mcpServers.map((server) => (
              <div key={server.name} className="agent-cron-item">
                <article className="agent-cron-row">
                  <span className={server.enabled ? "agent-mcp-status" : "agent-mcp-status agent-mcp-status--off"} />
                  <div>
                    <strong>{server.name}<small className="agent-skill-version"> {server.transportKind === "stdio" ? "stdio" : "http"}</small></strong>
                    <small>{server.transportKind === "stdio" ? `${server.command ?? ""} ${server.args.join(" ")}` : server.url}</small>
                  </div>
                  <button type="button" className="agent-cron-run" disabled={saving} onClick={() => void toggleMcp(server)} title={server.enabled ? "停用" : "启用"} aria-label={`${server.enabled ? "停用" : "启用"} ${server.name}`}>{server.enabled ? <Pause size={13} /> : <Play size={13} />}</button>
                  <button type="button" className="agent-mcp-delete" disabled={saving} onClick={() => setRemoveMcpCandidate(server)} aria-label={`删除 ${server.name}`}><Trash2 size={14} /></button>
                </article>
              </div>
            ))}</div>
            <button type="button" className="agent-mcp-add" disabled={saving} onClick={() => setMcpEditorOpen((value) => !value)}><Plus size={15} />添加 MCP 服务器<ChevronDown size={14} /></button>
            {mcpEditorOpen && <div className="agent-mcp-editor"><input value={mcpName} onChange={(event) => setMcpName(event.target.value)} placeholder="服务器名称（例如 filesystem）" /><div className="agent-mcp-transport"><button type="button" className={mcpTransport === "stdio" ? "agent-choice agent-choice--active" : "agent-choice"} onClick={() => setMcpTransport("stdio")}>stdio</button><button type="button" className={mcpTransport === "http" ? "agent-choice agent-choice--active" : "agent-choice"} onClick={() => setMcpTransport("http")}>http</button></div>{mcpTransport === "stdio" ? (<><input value={mcpCommand} onChange={(event) => setMcpCommand(event.target.value)} placeholder="启动命令，例如 npx" /><input value={mcpArgs} onChange={(event) => setMcpArgs(event.target.value)} placeholder="参数（空格分隔），例如 -y @modelcontextprotocol/server-filesystem D:/" /></>) : (<input value={mcpUrl} onChange={(event) => setMcpUrl(event.target.value)} placeholder="服务地址，例如 http://127.0.0.1:8000/mcp" />)}<button type="button" className="agent-mcp-save" disabled={saving} onClick={() => void addMcp()}>添加服务器</button></div>}
          </section>
          <section className="agent-settings-section">
            <div className="agent-settings-section__title"><Globe size={16} /><div><h3>联网搜索</h3><p>配置 Tavily API Key 后，阿洛娜与子代理可使用关键词搜索（web_search/web_extract）；不配置也能用 web_fetch 直接抓取指定网页。</p></div></div>
            <p className="agent-cron-hint">{tavilyKeyMasked ? `当前 Key：${tavilyKeyMasked}（重新输入可替换，留空保存可清除）` : "尚未配置。"}</p>
            <div className="agent-mcp-editor"><input type="password" value={tavilyKeyDraft} onChange={(event) => setTavilyKeyDraft(event.target.value)} placeholder="tvly-…（在 tavily.com 控制台获取）" /><button type="button" className="agent-mcp-save" disabled={saving} onClick={() => void saveTavilyKey()}>保存 Key</button></div>
          </section>
          <section className="agent-settings-section">
            <div className="agent-settings-section__title"><Code2 size={16} /><div><h3>Codex 编码委派</h3><p>开启后阿洛娜可把写代码/修 bug/重构等专业开发任务交给本机 Codex 执行，完成后自动回来汇报。需要本机已安装 Codex CLI 并完成登录。</p></div></div>
            <div className="agent-settings-choice-row">
              <button type="button" className={codexEnabled ? "agent-choice agent-choice--active" : "agent-choice"} disabled={saving} onClick={() => void saveCodex(true)}><Check size={14} />开启</button>
              <button type="button" className={!codexEnabled ? "agent-choice agent-choice--active" : "agent-choice"} disabled={saving} onClick={() => void saveCodex(false)}>关闭</button>
            </div>
            {codexEnabled && <div className="agent-mcp-editor">
              <input value={codexExecutable} onChange={(event) => setCodexExecutable(event.target.value)} placeholder="codex 可执行路径（留空自动从 PATH 探测）" />
              <input value={codexModel} onChange={(event) => setCodexModel(event.target.value)} placeholder="默认模型（留空用 Codex 默认，例如 gpt-5.1-codex）" />
              <input value={codexEffort} onChange={(event) => setCodexEffort(event.target.value)} placeholder="推理强度：low / medium / high / xhigh（可留空）" />
              <button type="button" className="agent-mcp-save" disabled={saving} onClick={() => void saveCodex(true)}>保存 Codex 配置</button>
            </div>}
          </section>
          <section className="agent-settings-section">
            <div className="agent-settings-section__title"><MessageCircle size={16} /><div><h3>微信通道</h3><p>扫码登录后，阿洛娜在微信里回复你的消息（iLink Bot，仅响应配对用户）。灰色协议能力，请知悉账号风险。</p></div></div>
            <p className="agent-cron-hint">
              {wechat?.hasCredentials
                ? `已登录${wechat.ownerUserId ? `，已配对用户 ${wechat.ownerUserId.slice(0, 8)}***` : "，等待首个用户发消息配对"}；状态：${wechat.online ? (wechat.status === "online" ? "在线" : wechat.status ?? "连接中") : "离线"}`
                : "尚未登录。"}
            </p>
            {wechatLoginStatus === "pending" || wechatLoginStatus === "scanned" ? (
              <div className="agent-wechat-qr">
                {wechatQr && <img src={wechatQr} alt="微信登录二维码" width={200} height={200} />}
                <p className="agent-cron-hint">{wechatLoginStatus === "scanned" ? "已扫码，请在微信中确认…" : "用微信扫码登录（二维码约 2 分钟过期，会自动刷新）"}</p>
              </div>
            ) : null}
            <div className="agent-settings-choice-row">
              {!wechat?.hasCredentials || wechatLoginStatus ? (
                <button type="button" className="agent-choice" disabled={saving || wechatLoginStatus === "pending" || wechatLoginStatus === "scanned"} onClick={() => void startWechatLogin()}>扫码登录</button>
              ) : null}
              {wechat?.hasCredentials ? (
                <button type="button" className={wechat.enabled ? "agent-choice agent-choice--active" : "agent-choice"} disabled={saving} onClick={() => void toggleWechat(!wechat.enabled)}>
                  {wechat.enabled ? "关闭通道" : "开启通道"}
                </button>
              ) : null}
              {wechat?.hasCredentials ? (
                <button type="button" className="agent-choice agent-choice--danger" disabled={saving} onClick={() => void unpairWechat()}>解除绑定</button>
              ) : null}
            </div>
          </section>
          <section className="agent-settings-section">
            <div className="agent-settings-section__title"><Gamepad2 size={16} /><div><h3>Minecraft 化身</h3><p>阿洛娜进入 Minecraft 世界：能看到环境、跟随、采集、在游戏聊天栏对话。需要本机安装 Node.js LTS，并先在 src-tauri/sidecar/minecraft 目录执行 npm install 安装依赖。游戏需开启「对局域网开放」。</p></div></div>
            <div className="agent-settings-choice-row">
              <button type="button" className={minecraftEnabled ? "agent-choice agent-choice--active" : "agent-choice"} disabled={saving} onClick={() => void saveMinecraft(!minecraftEnabled)}>
                {minecraftEnabled ? "已启用（点击关闭）" : "启用"}
              </button>
              <p className="agent-cron-hint" style={{ alignSelf: "center", margin: 0 }}>
                {minecraftConnected
                  ? "已进入世界"
                  : minecraftEnabled
                    ? "待命：开启游戏并「对局域网开放」后，对阿洛娜说「进我的世界」即可"
                    : "启用后可让阿洛娜进入 Minecraft 世界"}
              </p>
            </div>
            {minecraftEnabled && <div className="agent-mcp-editor">
              <input value={minecraftNodePath} onChange={(event) => setMinecraftNodePath(event.target.value)} placeholder="Node.js 路径（留空自动从 PATH 探测）" />
              <input value={minecraftBotName} onChange={(event) => setMinecraftBotName(event.target.value)} placeholder="游戏内名称（默认 Arona）" />
              <button type="button" className="agent-mcp-save" disabled={saving} onClick={() => void saveMinecraft(true)}>保存 Minecraft 配置</button>
            </div>}
          </section>
          <section className="agent-settings-section">
            <div className="agent-settings-section__title"><Clock3 size={16} /><div><h3>定时任务</h3><p>按设定时间让阿洛娜主动提醒或执行任务。</p></div><button type="button" className="agent-settings-refresh" disabled={saving} onClick={() => void reloadCron()} title="刷新定时任务"><RefreshCw size={14} /></button></div>
            <div className="agent-cron-list">{cronJobs.length === 0 ? <p>还没有定时任务。</p> : cronJobs.map((job) => (
              <div key={job.id} className="agent-cron-item">
                <article className="agent-cron-row">
                  <span className={cronPaused(job) ? "agent-mcp-status agent-mcp-status--off" : "agent-mcp-status"} />
                  <div>
                    <strong>{job.name || job.prompt || "未命名任务"}<small className="agent-skill-version"> {job.task ? "执行" : "提醒"}</small></strong>
                    <small>{cronScheduleDisplay(job)}{job.nextRunAt ? ` · 下次 ${job.nextRunAt.replace("T", " ").slice(0, 16)}` : ""}</small>
                    {job.lastStatus && <small className={/(?:error|failed|failure)/i.test(job.lastStatus) ? "agent-cron-last agent-cron-last--error" : "agent-cron-last"}>上次 {job.lastStatus}</small>}
                  </div>
                  <button type="button" className="agent-cron-run" disabled={saving} onClick={() => void toggleCron(job)} title={cronPaused(job) ? "恢复" : "暂停"} aria-label={`${cronPaused(job) ? "恢复" : "暂停"} ${job.name || job.id}`}>{cronPaused(job) ? <Play size={13} /> : <Pause size={13} />}</button>
                  <button type="button" className="agent-mcp-delete" disabled={saving} onClick={() => setRemoveCronCandidate(job)} aria-label={`删除 ${job.name || job.id}`}><Trash2 size={14} /></button>
                </article>
              </div>
            ))}</div>
            <button type="button" className="agent-mcp-add" disabled={saving} onClick={() => setCronEditorOpen((value) => !value)}><Plus size={15} />新建定时任务<ChevronDown size={14} /></button>
            {cronEditorOpen && <div className="agent-mcp-editor"><input value={cronName} onChange={(event) => setCronName(event.target.value)} placeholder="任务名称（可选），例如 喝水提醒" /><textarea value={cronPrompt} onChange={(event) => setCronPrompt(event.target.value)} placeholder="到时间后提醒老师的话，例如：老师，该喝水啦" rows={3} /><input value={cronSchedule} onChange={(event) => setCronSchedule(event.target.value)} placeholder="every 30m / 每天 09:00 / once at 2026-08-05 14:00" /><p className="agent-cron-hint">支持 <code>every 30m</code>（间隔）、<code>每天 09:00</code>（每日）与 <code>once at 2026-08-05 14:00</code>（一次性）。</p><button type="button" className="agent-mcp-save" disabled={saving} onClick={() => void addCron()}>创建任务</button></div>}
          </section>
        </div>}
        {removeCronCandidate && <div className="agent-mcp-confirm"><p>删除定时任务“{removeCronCandidate.name || removeCronCandidate.prompt || removeCronCandidate.id}”？此操作无法撤销。</p><button type="button" onClick={() => setRemoveCronCandidate(null)}>取消</button><button type="button" disabled={saving} onClick={() => void removeCron()}>删除任务</button></div>}
        {removeSkillCandidate && <div className="agent-mcp-confirm"><p>删除技能“{removeSkillCandidate.name}”？此操作无法撤销。</p><button type="button" onClick={() => setRemoveSkillCandidate(null)}>取消</button><button type="button" disabled={saving} onClick={() => void removeSkill()}>删除技能</button></div>}
        {removeMcpCandidate && <div className="agent-mcp-confirm"><p>删除 MCP 服务器“{removeMcpCandidate.name}”？此操作无法撤销。</p><button type="button" onClick={() => setRemoveMcpCandidate(null)}>取消</button><button type="button" disabled={saving} onClick={() => void removeMcp()}>删除服务器</button></div>}
      </section>
    </div>
  );
}
