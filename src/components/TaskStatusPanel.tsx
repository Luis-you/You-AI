import { invoke, isTauri } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";
import { CircleAlert, Hourglass, LoaderCircle, ListTodo } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { agentClient } from "../hermes/agentClient";
import { listCronJobs } from "../hermes/cronClient";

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
// 与 Rust 侧 APPROVAL_TIMEOUT（300s）保持一致，修改时两边同步。
const APPROVAL_TTL_MS = 5 * 60_000;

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
    let rebuildInFlight = false;

    const rebuild = async () => {
      // 5s 轮询带 in-flight 守卫：慢 invoke 不叠加；折叠时跳过 cron 查询只保活会话状态。
      if (rebuildInFlight) return;
      rebuildInFlight = true;
      const next: TaskEntry[] = [];
      try {
        // 进行中会话：读 Rust 侧活跃状态（自研内核无会话列表级 active 标记）。
        const active = await agentClient.activeConversation();
        if (active.isStreaming && active.conversationId) {
          next.push({
            id: `session-${active.conversationId}`,
            group: "working",
            title: "阿洛娜正在处理",
            subtitle: "正在处理",
            conversationId: active.conversationId,
            streaming: true,
          });
        } else if (await agentClient.anyStreaming()) {
          // 并发会话：其它会话有任务进行中（当前活跃会话未流式）。
          next.push({
            id: "session-any",
            group: "working",
            title: "阿洛娜正在处理其它任务",
            subtitle: "可新建会话并行提问",
            streaming: true,
          });
        }
      } catch {
        // 会话状态不可用时只展示本窗口已知状态。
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
      if (!collapsed) {
        try {
          const jobs = await listCronJobs();
          for (const job of jobs) {
            const status = String(job.lastStatus ?? "").toLowerCase();
            if (/(?:error|failed|failure)/.test(status)) {
              next.push({
                id: `cron-${job.id}`,
                group: "attention",
                title: job.name || job.prompt || "定时任务",
                subtitle: "上次执行失败",
              });
            }
          }
        } catch {
          // 定时任务不可用时静默降级。
        }
      }
      rebuildInFlight = false;
      if (!disposed) setEntries(next);
    };

    void rebuild();
    const sessionTimer = window.setInterval(() => void rebuild(), 5_000);
    return () => {
      disposed = true;
      window.clearInterval(sessionTimer);
    };
  }, [collapsed, nativeRuntime]);

  useEffect(() => {
    if (!nativeRuntime) return;
    return agentClient.onEvent((event) => {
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
      // 本轮推进即视为旧待确认项已处理。
      // D-010：早期还监听 turn.start / message.start，但内核从不发这两个事件；
      // 现按实际事件（新一轮工具开始 / 回复完成）清理，不再依赖 TTL 兜底。
      if (
        (event.type === "message.complete" || event.type === "tool.start") &&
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
      // 先写 Rust 侧活跃会话状态（再 emit 事件），避免聊天窗口尚未挂载时事件丢失。
      await invoke("select_active_hermes_conversation", {
        conversationId: entry.conversationId,
        isStreaming: entry.streaming ?? false,
      });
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
