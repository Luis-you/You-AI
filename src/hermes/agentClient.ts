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
    return {
      ...payload,
      approval_id: payload.approvalId,
      tool_name: toolName,
      action: description,
      detail: description,
    };
  }
  if (type === "tool.complete") {
    return {
      ...payload,
      name: payload.toolName,
      tool_name: payload.toolName,
      tool_call_id: payload.toolCallId ?? payload.id,
      status: payload.status ?? "completed",
    };
  }
  return payload;
}

class AgentClient {
  private listeners = new Set<(event: AgentGatewayEvent) => void>();
  private subscribed = false;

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

  private async subscribe() {
    // Rust 事件名 -> 前端事件类型（对齐 ChatPanel handler）
    const mapping: Array<[string, string]> = [
      ["message-delta", "message.delta"],
      ["message-complete", "message.complete"],
      ["tool-event", "tool.complete"],
      ["approval-request", "approval.request"],
      ["agent-error", "error"],
      ["agent-status", "agent.status"],
    ];
    const stops = await Promise.all(
      mapping.map(([rustEvent, frontendType]) =>
        listen<Record<string, unknown>>(rustEvent, ({ payload }) => {
          const event: AgentGatewayEvent = {
            type: frontendType,
            sessionId: typeof payload.sessionId === "string" ? payload.sessionId : undefined,
            payload: normalizePayload(frontendType, payload),
          };
          for (const listener of [...this.listeners]) listener(event);
        }),
      ),
    );
    // 订阅生命周期与应用同长；页面卸载时由 Tauri 自动清理。
    if (stops.length > 0) {
      // 保持引用避免被 GC
      void stops;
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
}

export const agentClient = new AgentClient();
