import { invoke } from "@tauri-apps/api/core";
import { Check, ChevronDown, Clock3, FolderOpen, Pause, Play, Plus, RefreshCw, Server, ShieldCheck, SlidersHorizontal, Trash2, X } from "lucide-react";
import { useEffect, useState } from "react";
import {
  addHermesMcpServer,
  createHermesCronJob,
  listHermesCronJobs,
  listHermesMcpServers,
  listHermesSkills,
  removeHermesCronJob,
  removeHermesMcpServer,
  setHermesCronJobPaused,
  setHermesMcpEnabled,
  triggerHermesCronJob,
  toggleHermesSkill,
  type HermesCronJob,
  type HermesMcpServer,
  type HermesSkill,
} from "../hermes/dashboard";
import { hermesGateway } from "../hermes/gateway";

type ActionDirectory = { directory: string | null };
type AgentPermissions = { commandMode: "ask" | "yolo" };

type Props = { open: boolean; onClose: () => void };

function failure(error: unknown) {
  return error instanceof Error ? error.message : String(error || "操作未完成，请稍后重试。");
}

function cronScheduleDisplay(job: HermesCronJob) {
  if (typeof job.schedule === "string") return job.schedule;
  return job.schedule?.display || job.schedule?.expr || job.schedule?.run_at || job.schedule_display || "未设置";
}

function cronPaused(job: HermesCronJob) {
  return job.state === "paused" || job.enabled === false;
}

export function AgentSettingsDialog({ open, onClose }: Props) {
  const [workspace, setWorkspace] = useState("");
  const [commandMode, setCommandMode] = useState<"ask" | "yolo">("ask");
  const [skills, setSkills] = useState<HermesSkill[]>([]);
  const [mcpServers, setMcpServers] = useState<HermesMcpServer[]>([]);
  const [cronJobs, setCronJobs] = useState<HermesCronJob[]>([]);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [mcpEditorOpen, setMcpEditorOpen] = useState(false);
  const [mcpName, setMcpName] = useState("");
  const [mcpTransport, setMcpTransport] = useState<"stdio" | "http">("stdio");
  const [mcpTarget, setMcpTarget] = useState("");
  const [mcpArgs, setMcpArgs] = useState("");
  const [removeCandidate, setRemoveCandidate] = useState<string | null>(null);
  const [cronEditorOpen, setCronEditorOpen] = useState(false);
  const [cronName, setCronName] = useState("");
  const [cronPrompt, setCronPrompt] = useState("");
  const [cronSchedule, setCronSchedule] = useState("0 9 * * *");
  const [removeCronCandidate, setRemoveCronCandidate] = useState<HermesCronJob | null>(null);

  const load = async () => {
    setLoading(true);
    setError(null);
    try {
      const [directory, permissions, nextSkills, nextMcp, nextCronJobs] = await Promise.all([
        invoke<ActionDirectory>("get_action_directory"),
        invoke<AgentPermissions>("get_agent_permissions"),
        listHermesSkills(),
        listHermesMcpServers(),
        listHermesCronJobs(),
      ]);
      setWorkspace(directory.directory ?? "");
      setCommandMode(permissions.commandMode);
      setSkills(nextSkills);
      setMcpServers(nextMcp);
      setCronJobs(nextCronJobs);
    } catch (loadError) {
      setError(failure(loadError));
    } finally {
      setLoading(false);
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

  const saveApprovalMode = async (next: "ask" | "yolo") => {
    setSaving(true);
    setError(null);
    try {
      const saved = await invoke<AgentPermissions>("save_agent_permissions", { input: { commandMode: next } });
      await invoke("set_hermes_yolo_mode", { input: { enabled: saved.commandMode === "yolo" } });
      setCommandMode(saved.commandMode);
      setMessage(next === "yolo" ? "已允许 Agent 自动执行命令。" : "已恢复命令确认。 ");
    } catch (saveError) {
      setError(failure(saveError));
    } finally {
      setSaving(false);
    }
  };

  const changeSkill = async (skill: HermesSkill) => {
    setSaving(true);
    setError(null);
    try {
      await toggleHermesSkill(skill.name, !skill.enabled);
      await hermesGateway.request("skills.reload");
      setSkills((current) => current.map((item) => item.name === skill.name ? { ...item, enabled: !skill.enabled } : item));
    } catch (saveError) {
      setError(failure(saveError));
    } finally {
      setSaving(false);
    }
  };

  const reloadMcp = async () => {
    setSaving(true);
    setError(null);
    try {
      await hermesGateway.request("reload.mcp", { confirm: true });
      setMcpServers(await listHermesMcpServers());
      setMessage("MCP 已重新载入，新对话会使用最新工具。 ");
    } catch (reloadError) {
      setError(failure(reloadError));
    } finally {
      setSaving(false);
    }
  };

  const addMcp = async () => {
    const name = mcpName.trim();
    const target = mcpTarget.trim();
    const args = mcpArgs.split(/\r?\n/).map((value) => value.trim()).filter(Boolean);
    if (!/^[A-Za-z0-9_-]{1,64}$/.test(name)) {
      setError("MCP 名称只能使用字母、数字、下划线和连字符。");
      return;
    }
    if (!target || (mcpTransport === "http" && !/^https?:\/\//i.test(target))) {
      setError(mcpTransport === "http" ? "请输入以 http:// 或 https:// 开头的服务地址。" : "请输入启动命令。");
      return;
    }
    setSaving(true);
    setError(null);
    try {
      await addHermesMcpServer(mcpTransport === "http" ? { name, url: target } : { name, command: target, args });
      setMcpEditorOpen(false);
      setMcpName("");
      setMcpTarget("");
      setMcpArgs("");
      await reloadMcp();
    } catch (addError) {
      setError(failure(addError));
      setSaving(false);
    }
  };

  const toggleMcp = async (server: HermesMcpServer) => {
    setSaving(true);
    setError(null);
    try {
      await setHermesMcpEnabled(server.name, !server.enabled);
      await reloadMcp();
    } catch (toggleError) {
      setError(failure(toggleError));
      setSaving(false);
    }
  };

  const removeMcp = async () => {
    if (!removeCandidate) return;
    setSaving(true);
    setError(null);
    try {
      await removeHermesMcpServer(removeCandidate);
      setRemoveCandidate(null);
      await reloadMcp();
    } catch (removeError) {
      setError(failure(removeError));
      setSaving(false);
    }
  };

  const reloadCron = async () => {
    setSaving(true);
    setError(null);
    try {
      setCronJobs(await listHermesCronJobs());
    } catch (reloadError) {
      setError(failure(reloadError));
    } finally {
      setSaving(false);
    }
  };

  const addCron = async () => {
    const prompt = cronPrompt.trim();
    const schedule = cronSchedule.trim();
    if (!prompt || !schedule) {
      setError("请填写任务内容和执行时间。");
      return;
    }
    setSaving(true);
    setError(null);
    try {
      await createHermesCronJob({ name: cronName.trim() || undefined, prompt, schedule });
      setCronEditorOpen(false);
      setCronName("");
      setCronPrompt("");
      setCronSchedule("0 9 * * *");
      setCronJobs(await listHermesCronJobs());
      setMessage("定时任务已创建。");
    } catch (addError) {
      setError(failure(addError));
    } finally {
      setSaving(false);
    }
  };

  const toggleCron = async (job: HermesCronJob) => {
    setSaving(true);
    setError(null);
    try {
      await setHermesCronJobPaused(job.id, !cronPaused(job));
      setCronJobs(await listHermesCronJobs());
    } catch (toggleError) {
      setError(failure(toggleError));
    } finally {
      setSaving(false);
    }
  };

  const triggerCron = async (job: HermesCronJob) => {
    setSaving(true);
    setError(null);
    try {
      await triggerHermesCronJob(job.id);
      setMessage("已请求立即执行该定时任务。");
    } catch (triggerError) {
      setError(failure(triggerError));
    } finally {
      setSaving(false);
    }
  };

  const removeCron = async () => {
    if (!removeCronCandidate) return;
    setSaving(true);
    setError(null);
    try {
      await removeHermesCronJob(removeCronCandidate.id);
      setRemoveCronCandidate(null);
      setCronJobs(await listHermesCronJobs());
      setMessage("定时任务已删除。");
    } catch (removeError) {
      setError(failure(removeError));
    } finally {
      setSaving(false);
    }
  };

  if (!open) return null;
  return (
    <div className="agent-settings-backdrop" role="presentation" onMouseDown={(event) => event.currentTarget === event.target && onClose()}>
      <section className="agent-settings-dialog" role="dialog" aria-modal="true" aria-labelledby="agent-settings-title">
        <header className="agent-settings-dialog__header">
          <div><span className="eyebrow">HERMES AGENT</span><h2 id="agent-settings-title">对话设置</h2></div>
          <button type="button" className="agent-settings-close" onClick={onClose} aria-label="关闭对话设置"><X size={18} /></button>
        </header>
        <p className="agent-settings-intro">这些选项直接影响阿洛娜在当前电脑上的行动方式。</p>
        {error && <p className="agent-settings-notice agent-settings-notice--error" role="alert">{error}</p>}
        {message && <p className="agent-settings-notice">{message}</p>}
        {loading ? <p className="agent-settings-loading">正在读取 Hermes 配置…</p> : <div className="agent-settings-scroll">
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
            <div className="agent-settings-section__title"><SlidersHorizontal size={16} /><div><h3>Skills</h3><p>启用的 Skills 会成为 Agent 可调用的专长。</p></div><button type="button" className="agent-settings-refresh" disabled={saving} onClick={() => void load()} title="刷新"><RefreshCw size={14} /></button></div>
            <div className="agent-skill-list">{skills.length === 0 ? <p>没有读取到可用 Skills。</p> : skills.map((skill) => <label key={skill.name} className="agent-skill-row"><input type="checkbox" checked={skill.enabled} disabled={saving} onChange={() => void changeSkill(skill)} /><span><strong>{skill.name}</strong><small>{skill.category || skill.provenance || "通用"}{skill.description ? ` · ${skill.description}` : ""}</small></span></label>)}</div>
          </section>
          <section className="agent-settings-section">
            <div className="agent-settings-section__title"><Server size={16} /><div><h3>MCP 服务</h3><p>为 Agent 添加本地或远程的外部工具。</p></div><button type="button" className="agent-settings-refresh" disabled={saving} onClick={() => void reloadMcp()} title="重新载入 MCP"><RefreshCw size={14} /></button></div>
            <div className="agent-mcp-list">{mcpServers.length === 0 ? <p>还没有 MCP 服务。添加后会在新对话中生效。</p> : mcpServers.map((server) => <article key={server.name} className="agent-mcp-row"><span className={server.enabled ? "agent-mcp-status" : "agent-mcp-status agent-mcp-status--off"} /><div><strong>{server.name}</strong><small>{server.transport === "http" ? server.url : [server.command, ...(server.args ?? [])].filter(Boolean).join(" ")}</small></div><label className="agent-switch" title={server.enabled ? "停用" : "启用"}><input type="checkbox" checked={server.enabled} disabled={saving} onChange={() => void toggleMcp(server)} /><span /></label><button type="button" className="agent-mcp-delete" disabled={saving} onClick={() => setRemoveCandidate(server.name)} aria-label={`删除 ${server.name}`}><Trash2 size={14} /></button></article>)}</div>
            <button type="button" className="agent-mcp-add" disabled={saving} onClick={() => setMcpEditorOpen((value) => !value)}><Plus size={15} />添加 MCP 服务<ChevronDown size={14} /></button>
            {mcpEditorOpen && <div className="agent-mcp-editor"><input value={mcpName} onChange={(event) => setMcpName(event.target.value)} placeholder="服务名称，例如 filesystem" /><div className="agent-settings-choice-row"><button type="button" className={mcpTransport === "stdio" ? "agent-choice agent-choice--active" : "agent-choice"} onClick={() => setMcpTransport("stdio")}>本地命令</button><button type="button" className={mcpTransport === "http" ? "agent-choice agent-choice--active" : "agent-choice"} onClick={() => setMcpTransport("http")}>HTTP 服务</button></div><input value={mcpTarget} onChange={(event) => setMcpTarget(event.target.value)} placeholder={mcpTransport === "http" ? "https://mcp.example.com" : "命令，例如 npx"} />{mcpTransport === "stdio" && <textarea value={mcpArgs} onChange={(event) => setMcpArgs(event.target.value)} placeholder={"启动参数，每行一个，例如：\n-y\n@modelcontextprotocol/server-filesystem"} rows={3} />}<button type="button" className="agent-mcp-save" disabled={saving} onClick={() => void addMcp()}>保存并载入</button></div>}
          </section>
          <section className="agent-settings-section">
            <div className="agent-settings-section__title"><Clock3 size={16} /><div><h3>定时任务</h3><p>按设定时间让 Agent 主动执行任务，结果投递到本机。</p></div><button type="button" className="agent-settings-refresh" disabled={saving} onClick={() => void reloadCron()} title="刷新定时任务"><RefreshCw size={14} /></button></div>
            <div className="agent-cron-list">{cronJobs.length === 0 ? <p>还没有定时任务。</p> : cronJobs.map((job) => <article key={job.id} className="agent-cron-row"><span className={cronPaused(job) ? "agent-mcp-status agent-mcp-status--off" : "agent-mcp-status"} /><div><strong>{job.name || job.prompt || "未命名任务"}</strong><small>{cronScheduleDisplay(job)}{job.next_run_at || job.next_run ? ` · 下次 ${job.next_run_at || job.next_run}` : ""}</small></div><button type="button" className="agent-cron-run" disabled={saving} onClick={() => void triggerCron(job)} title="立即执行" aria-label={`立即执行 ${job.name || job.id}`}><Play size={13} /></button><button type="button" className="agent-cron-run" disabled={saving} onClick={() => void toggleCron(job)} title={cronPaused(job) ? "恢复" : "暂停"} aria-label={`${cronPaused(job) ? "恢复" : "暂停"} ${job.name || job.id}`}>{cronPaused(job) ? <Play size={13} /> : <Pause size={13} />}</button><button type="button" className="agent-mcp-delete" disabled={saving} onClick={() => setRemoveCronCandidate(job)} aria-label={`删除 ${job.name || job.id}`}><Trash2 size={14} /></button></article>)}</div>
            <button type="button" className="agent-mcp-add" disabled={saving} onClick={() => setCronEditorOpen((value) => !value)}><Plus size={15} />新建定时任务<ChevronDown size={14} /></button>
            {cronEditorOpen && <div className="agent-mcp-editor"><input value={cronName} onChange={(event) => setCronName(event.target.value)} placeholder="任务名称（可选），例如 每日待办" /><textarea value={cronPrompt} onChange={(event) => setCronPrompt(event.target.value)} placeholder="到时间后让阿洛娜做什么？" rows={3} /><input value={cronSchedule} onChange={(event) => setCronSchedule(event.target.value)} placeholder="例如 0 9 * * *" /><p className="agent-cron-hint">支持 <code>every 30m</code>、五字段 Cron <code>0 9 * * *</code>，或一次性时间 <code>2026-08-01T09:00</code>。</p><button type="button" className="agent-mcp-save" disabled={saving} onClick={() => void addCron()}>创建任务</button></div>}
          </section>
        </div>}
        {removeCandidate && <div className="agent-mcp-confirm"><p>删除 MCP 服务“{removeCandidate}”？这不会删除你电脑上的程序或文件。</p><button type="button" onClick={() => setRemoveCandidate(null)}>取消</button><button type="button" disabled={saving} onClick={() => void removeMcp()}>删除服务</button></div>}
        {removeCronCandidate && <div className="agent-mcp-confirm"><p>删除定时任务“{removeCronCandidate.name || removeCronCandidate.prompt || removeCronCandidate.id}”？此操作无法撤销。</p><button type="button" onClick={() => setRemoveCronCandidate(null)}>取消</button><button type="button" disabled={saving} onClick={() => void removeCron()}>删除任务</button></div>}
      </section>
    </div>
  );
}
