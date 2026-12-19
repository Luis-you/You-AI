import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

// 自研 Agent 内核（rig）前端客户端：替代 Hermes WS gateway。
// 事件经 Tauri 广播，无连接管理/重连/心跳；命令直连 Rust。
// 事件名与旧 ChatPanel handler 对齐（message.delta / message.complete / tool.* / approval.request / error）。

export type AgentGatewayEvent = {
  type: string;
  sessionId?: string;
  payload: Record<string, unknown>;
};

export type AgentConversationSummary = {
  id: string;
  title: string | null;
  updatedAt: string;
  lastMessagePreview: string | null;
};

export type AgentHistoryMessage = {
  id: string;
  role: string;
  content: string;
  createdAt: string;
};

type AgentSubmitInput = {
  key: string;
  text: string;
  storageText: string;
};

// Rust 侧事件 payload 使用 camelCase；ChatPanel 的 handler 读取的是旧 Hermes 事件的
// snake_case 字段（approval_id/tool_name/action 等）。在此归一化，保证审批卡与工具活动卡正常。
function normalizePayload(type: string, payload: Record<string, unknown>): Record<string, unknown> {
  if (type === "approval.request") {
    const toolName = String(payload.toolName ?? "tool");
    const description = String(payload.description ?? "");
    // H5：审批卡展示截断后的工具参数（argsPreview），无参数时回退描述文案。
    const argsPreview = typeof payload.argsPreview === "string" ? payload.argsPreview.trim() : "";
    return {
      ...payload,
      approval_id: payload.approvalId,
      tool_name: toolName,
      action: description,
      detail: argsPreview || description,
    };
  }
  if (type.startsWith("tool.")) {
    return {
      ...payload,
      name: payload.toolName,
      tool_name: payload.toolName,
      tool_call_id: payload.toolCallId ?? payload.id,
      status: payload.status ?? (type === "tool.start" ? "running" : "completed"),
    };
  }
  return payload;
}

/** Rust `tool-event` 携带 status（running / completed / failed）。
 *  D-004：早期实现一律映射为 `tool.complete`，导致「工具开始」永不被识别——
 *  同一工具多次调用的计数永远停在 1，「运行中」判定也失真。现按 status 分流。 */
function resolveEventType(rustEvent: string, payload: Record<string, unknown>): string {
  if (rustEvent !== "tool-event") return "";
  const status = String(payload.status ?? "").toLowerCase();
  if (status === "running") return "tool.start";
  if (status === "failed") return "tool.failed";
  return "tool.complete";
}

class AgentClient {
  private listeners = new Set<(event: AgentGatewayEvent) => void>();
  private subscribed = false;
  private conversationReadyListeners = new Set<(conversationId: string, key?: string) => void>();

  onEvent(listener: (event: AgentGatewayEvent) => void): () => void {
    this.listeners.add(listener);
    if (!this.subscribed && isTauri()) {
      this.subscribed = true;
      void this.subscribe();
    }
    return () => {
      this.listeners.delete(listener);
    };
  }

  /** 提交早期（流式开始前）Rust 广播的会话就绪回调：用于设置事件分流绑定。
   *  事件全局广播到所有窗口，携带 key 供订阅方校验属于本窗口的在途提交。 */
  onConversationReady(listener: (conversationId: string, key?: string) => void): () => void {
    this.conversationReadyListeners.add(listener);
    if (!this.subscribed && isTauri()) {
      this.subscribed = true;
      void this.subscribe();
    }
    return () => {
      this.conversationReadyListeners.delete(listener);
    };
  }

  private async subscribe() {
    // Rust 事件名 -> 前端事件类型（对齐 ChatPanel handler）
    const mapping: Array<[string, string]> = [
      ["message-delta", "message.delta"],
      ["message-complete", "message.complete"],
      ["tool-event", "tool.complete"],
      ["approval-request", "approval.request"],
      ["agent-error", "error"],
      ["agent-status", "agent.status"],
      ["plan-updated", "plan.updated"],
    ];
    try {
      // 会话就绪事件（提交早期）：独立于普通事件流，直接回调。
      const readyStop = await listen<{ sessionId: string; key?: string }>("agent-conversation-ready", ({ payload }) => {
        if (typeof payload.sessionId !== "string") return;
        for (const listener of [...this.conversationReadyListeners]) listener(payload.sessionId, payload.key);
      });
      const stops = await Promise.all(
        mapping.map(([rustEvent, frontendType]) =>
          listen<Record<string, unknown>>(rustEvent, ({ payload }) => {
            // tool-event 按 status 分流为 tool.start / tool.complete / tool.failed。
            const type = resolveEventType(rustEvent, payload) || frontendType;
            const event: AgentGatewayEvent = {
              type,
              sessionId: typeof payload.sessionId === "string" ? payload.sessionId : undefined,
              payload: normalizePayload(type, payload),
            };
            for (const listener of [...this.listeners]) listener(event);
          }),
        ),
      );
      // 订阅生命周期与应用同长；页面卸载时由 Tauri 自动清理。
      if (stops.length > 0 || readyStop) {
        // 保持引用避免被 GC
        void stops;
        void readyStop;
      }
    } catch (error) {
      // listen 失败（WebView 事件层未就绪等）不能永久死亡：退避后重订阅，
      // 否则只剩历史轮询兜底、delta/审批/工具事件全部丢失。
      console.error("[agentClient] event subscribe failed, will retry:", error);
      this.subscribed = false;
      window.setTimeout(() => {
        if (this.subscribed) return;
        if (this.listeners.size === 0 && this.conversationReadyListeners.size === 0) return;
        this.subscribed = true;
        void this.subscribe();
      }, 2_000);
    }
  }

  async submit(
    key: string,
    text: string,
    onSessionReady?: (conversationId: string) => void,
    storageText?: string,
  ): Promise<string> {
    const input: AgentSubmitInput = {
      key,
      text,
      storageText: storageText ?? text,
    };
    // Rust 命令参数为平铺（key/text/storageText），非 input 包装。
    const conversationId = await invoke<string>("agent_submit", input);
    // 新内核无“运行时短 ID”：事件 sessionId 即持久会话 ID。
    onSessionReady?.(conversationId);
    return conversationId;
  }

  async interrupt(key: string): Promise<void> {
    await invoke("agent_interrupt", { key });
  }

  abandon(_key: string, _reason?: string): void {
    // 新内核：中断由 Rust 侧收尾并广播 message-complete(interrupted)，无需本地结算。
  }

  async closeSession(key: string): Promise<void> {
    await invoke("agent_close_conversation", { key });
  }

  forgetSession(_key: string): void {
    // 无本地会话缓存。
  }

  async resumeSession(key: string, conversationId: string): Promise<string> {
    await invoke("agent_resume_conversation", { key, conversationId });
    return conversationId;
  }

  async listSessions(): Promise<AgentConversationSummary[]> {
    return invoke<AgentConversationSummary[]>("agent_list_conversations");
  }

  async getHistory(conversationId: string): Promise<AgentHistoryMessage[]> {
    return invoke<AgentHistoryMessage[]>("agent_conversation_history", { conversationId });
  }

  async deleteSession(conversationId: string): Promise<void> {
    await invoke("agent_delete_conversation", { conversationId });
  }

  async respondApproval(_key: string, token: string, approved: boolean): Promise<void> {
    await invoke("agent_approval_respond", { approvalId: token, decision: approved });
  }

  async activeConversation(): Promise<{ conversationId: string | null; isStreaming: boolean }> {
    return invoke("agent_active_conversation");
  }

  async sessionStreaming(conversationId: string): Promise<boolean> {
    return invoke<boolean>("agent_session_streaming", { conversationId });
  }

  async anyStreaming(): Promise<boolean> {
    return invoke<boolean>("agent_any_streaming");
  }
}

export const agentClient = new AgentClient();
