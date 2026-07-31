import { invoke, isTauri } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";
import { CircleAlert, Hourglass, LoaderCircle, ListTodo } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { listHermesCronJobs, listHermesSessionRows } from "../hermes/dashboard";
import { hermesGateway } from "../hermes/gateway";

type TaskGroup = "working" | "waiting" | "attention";

type TaskEntry = {
  id: string;
  group: TaskGroup;
  title: string;
  subtitle?: string;
  conversationId?: string;
  streaming?: boolean;
};

type PendingApproval = {
  token: string;
  sessionId: string;
  action: string;
  seenAt: number;
};

const COLLAPSE_STORAGE_KEY = "you-ai-task-panel-collapsed";
const APPROVAL_TTL_MS = 5 * 60_000;

function sessionTitle(row: { title?: string; preview?: string; id: string }) {
  const title = (row.title ?? "").trim();
  const preview = (row.preview ?? "").trim();
  return title || preview.slice(0, 24) || `会话 ${row.id.slice(0, 8)}`;
}

// 借鉴 cc-haha 的桌宠任务面板：按状态分组展示正在进行的工作，
// 点击行唤起详细聊天窗口并跳到对应会话。
export function TaskStatusPanel() {
  const [entries, setEntries] = useState<TaskEntry[]>([]);
  const [collapsed, setCollapsed] = useState(() => {
    try {
      return window.localStorage.getItem(COLLAPSE_STORAGE_KEY) !== "0";
    } catch {
      return true;
    }
  });
  const approvalsRef = useRef(new Map<string, PendingApproval>());
  const nativeRuntime = isTauri();

  useEffect(() => {
    if (!nativeRuntime) return;
    let disposed = false;

    const rebuild = async () => {
      const next: TaskEntry[] = [];
      try {
        const rows = await listHermesSessionRows(50);
        for (const row of rows) {
          if (row.is_active || row.active) {
            next.push({
              id: `session-${row.id}`,
              group: "working",
              title: sessionTitle(row),
              subtitle: "正在处理",
              conversationId: row.id,
              streaming: true,
            });
          }
        }
      } catch {
        // 会话列表不可用时只展示本窗口已知状态。
      }
      const now = Date.now();
      for (const [token, approval] of approvalsRef.current) {
        if (now - approval.seenAt > APPROVAL_TTL_MS) {
          approvalsRef.current.delete(token);
          continue;
        }
        next.push({
          id: `approval-${token}`,
          group: "waiting",
          title: approval.action,
          subtitle: "等待你的确认",
          conversationId: approval.sessionId || undefined,
        });
      }
      try {
        const jobs = await listHermesCronJobs();
        for (const job of jobs) {
          const status = String(job.last_status ?? "").toLowerCase();
          if (/(?:error|failed|failure)/.test(status)) {
            next.push({
              id: `cron-${job.id}`,
              group: "attention",
              title: job.name || job.prompt || "定时任务",
              subtitle: job.last_error ? `上次执行失败：${job.last_error.slice(0, 40)}` : "上次执行失败",
            });
          }
        }
      } catch {
        // 定时任务不可用时静默降级。
      }
      if (!disposed) setEntries(next);
    };

    void rebuild();
    const sessionTimer = window.setInterval(() => void rebuild(), 5_000);
    return () => {
      disposed = true;
      window.clearInterval(sessionTimer);
    };
  }, [nativeRuntime]);

  useEffect(() => {
    if (!nativeRuntime) return;
    return hermesGateway.onEvent((event) => {
      if (event.type === "approval.request") {
        const token = String(event.payload.approval_id ?? event.payload.id ?? event.payload.token ?? "");
        if (!token) return;
        approvalsRef.current.set(token, {
          token,
          sessionId: event.sessionId ?? "",
          action: String(event.payload.action ?? event.payload.title ?? "需要确认的操作"),
          seenAt: Date.now(),
        });
        return;
      }
      // 会话恢复推进（新一轮开始/回复完成）后，旧的待确认项视为已处理。
      if (
        (event.type === "turn.start" || event.type === "message.start" || event.type === "message.complete") &&
        event.sessionId
      ) {
        for (const [token, approval] of approvalsRef.current) {
          if (approval.sessionId === event.sessionId) approvalsRef.current.delete(token);
        }
      }
    });
  }, [nativeRuntime]);

  if (!nativeRuntime) return null;

  const toggleCollapsed = () => {
    setCollapsed((current) => {
      const next = !current;
      try {
        window.localStorage.setItem(COLLAPSE_STORAGE_KEY, next ? "1" : "0");
      } catch {
        // 存储不可用时仅影响记忆展开状态。
      }
      return next;
    });
  };

  const openEntry = async (entry: TaskEntry) => {
    if (!entry.conversationId) return;
    try {
      await invoke("open_chat_window");
      await emit("hermes-conversation-selected", {
        conversationId: entry.conversationId,
        isStreaming: entry.streaming ?? false,
      });
    } catch {
      // 窗口唤起失败时面板保持原状。
    }
  };

  const groups: Array<{ key: TaskGroup; label: string; icon: typeof LoaderCircle; className: string }> = [
    { key: "working", label: "进行中", icon: LoaderCircle, className: "task-panel__group--working" },
    { key: "waiting", label: "等待确认", icon: Hourglass, className: "task-panel__group--waiting" },
    { key: "attention", label: "需要注意", icon: CircleAlert, className: "task-panel__group--attention" },
  ];

  if (entries.length === 0) return null;

  return (
    <aside className={`task-panel${collapsed ? " task-panel--collapsed" : ""}`} aria-label="任务状态">
      <button className="task-panel__badge" type="button" onClick={toggleCollapsed} aria-expanded={!collapsed}>
        <ListTodo size={13} aria-hidden="true" />
        <span>{entries.length}</span>
      </button>
      {!collapsed && (
        <div className="task-panel__body">
          {groups.map((group) => {
            const rows = entries.filter((entry) => entry.group === group.key);
            if (rows.length === 0) return null;
            const GroupIcon = group.icon;
            return (
              <section key={group.key} className={`task-panel__group ${group.className}`}>
                <header>
                  <GroupIcon size={12} aria-hidden="true" />
                  <span>{group.label}</span>
                </header>
                {rows.map((entry) => (
                  <button
                    key={entry.id}
                    className="task-panel__row"
                    type="button"
                    disabled={!entry.conversationId}
                    onClick={() => void openEntry(entry)}
                  >
                    <strong>{entry.title}</strong>
                    {entry.subtitle && <small>{entry.subtitle}</small>}
                  </button>
                ))}
              </section>
            );
          })}
        </div>
      )}
    </aside>
  );
}
