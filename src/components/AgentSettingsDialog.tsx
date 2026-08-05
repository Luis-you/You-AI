import { invoke } from "@tauri-apps/api/core";
import { Check, ChevronDown, Clock3, FolderOpen, Pause, Play, Plus, RefreshCw, ShieldCheck, Trash2, X } from "lucide-react";
import { useEffect, useState } from "react";
import {
  createCronJob,
  deleteCronJob,
  listCronJobs,
  parseCronSchedule,
  setCronEnabled,
  type CronJob,
} from "../hermes/cronClient";

type ActionDirectory = { directory: string | null };
type AgentPermissions = { commandMode: "ask" | "yolo" };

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

  const load = async () => {
    setLoading(true);
    setError(null);
    try {
      const [directory, permissions, nextCronJobs] = await Promise.all([
        invoke<ActionDirectory>("get_action_directory"),
        invoke<AgentPermissions>("get_agent_permissions"),
        listCronJobs(),
      ]);
      setWorkspace(directory.directory ?? "");
      setCommandMode(permissions.commandMode);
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

  if (!open) return null;
  return (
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
            <div className="agent-settings-section__title"><Clock3 size={16} /><div><h3>定时任务</h3><p>按设定时间让阿洛娜主动提醒或执行任务。</p></div><button type="button" className="agent-settings-refresh" disabled={saving} onClick={() => void reloadCron()} title="刷新定时任务"><RefreshCw size={14} /></button></div>
            <div className="agent-cron-list">{cronJobs.length === 0 ? <p>还没有定时任务。</p> : cronJobs.map((job) => (
              <div key={job.id} className="agent-cron-item">
                <article className="agent-cron-row">
                  <span className={cronPaused(job) ? "agent-mcp-status agent-mcp-status--off" : "agent-mcp-status"} />
                  <div>
                    <strong>{job.name || job.prompt || "未命名任务"}</strong>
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
      </section>
    </div>
  );
}
