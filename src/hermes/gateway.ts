import { invoke, isTauri } from "@tauri-apps/api/core";

export type HermesGatewayEvent = {
  type: string;
  sessionId?: string;
  payload: Record<string, unknown>;
};

type GatewayConfig = {
  ready: boolean;
  gatewayUrl?: string;
  defaultCwd: string;
  message: string;
};

type ActionDirectory = { directory: string | null };

export type HermesSessionSummary = {
  id: string;
  title: string;
  preview: string;
  started_at: number;
  message_count: number;
  source: string;
};

export type HermesHistoryMessage = {
  role: string;
  text: string;
};

type PendingRequest = {
  resolve: (value: unknown) => void;
  reject: (reason: Error) => void;
  timer: number;
};

class HermesGateway {
  private static readonly HEARTBEAT_INTERVAL_MS = 30_000;
  private static readonly HEARTBEAT_TIMEOUT_MS = 10_000;
  private static readonly MAX_BACKOFF_MS = 30_000;
  private socket: WebSocket | null = null;
  private connecting: Promise<void> | null = null;
  private nextId = 1;
  private pending = new Map<string, PendingRequest>();
  private listeners = new Set<(event: HermesGatewayEvent) => void>();
  private completions = new Map<string, { resolve: () => void; reject: (error: Error) => void }>();
  private sessions = new Map<string, string>();
  private persistentSessions = new Map<string, string>();
  private reconnectTimer: number | null = null;
  private reconnectAttempts = 0;
  private reattaching = false;
  private heartbeatTimer: number | null = null;

  onEvent(listener: (event: HermesGatewayEvent) => void) {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  private emit(event: HermesGatewayEvent) {
    for (const listener of this.listeners) listener(event);
    if (event.type === "message.complete") {
      const completion = this.completions.get(event.sessionId ?? "");
      const text = String(event.payload.text ?? event.payload.content ?? event.payload.message ?? "");
      if (event.payload.status === "error") {
        completion?.reject(new Error(text || "Hermes Agent 执行失败。"));
      } else {
        completion?.resolve();
      }
      this.completions.delete(event.sessionId ?? "");
    }
    if (event.type === "error") {
      const completion = this.completions.get(event.sessionId ?? "");
      completion?.reject(new Error(String(event.payload.message ?? "Hermes Agent 执行失败。")));
      this.completions.delete(event.sessionId ?? "");
    }
  }

  private async config(): Promise<GatewayConfig> {
    return invoke<GatewayConfig>("get_hermes_gateway_config");
  }

  private replaceSessionId(key: string, sessionId: string) {
    const previous = this.sessions.get(key);
    this.sessions.set(key, sessionId);
    if (!previous || previous === sessionId) return;
    const completion = this.completions.get(previous);
    if (completion) {
      this.completions.delete(previous);
      this.completions.set(sessionId, completion);
    }
  }

  // 借鉴 cc-haha 的 WS 协议：无限重试（只有关闭会话才停）、退避 1s→30s 封顶。
  // 服务端任务不会因客户端断开而停止，所以等待中的提交跨重连保持 pending。
  private scheduleReconnect() {
    if (this.reconnectTimer !== null) return;
    const delay = Math.min(1_000 * 2 ** this.reconnectAttempts, HermesGateway.MAX_BACKOFF_MS);
    this.reconnectAttempts += 1;
    this.emit({ type: "gateway.reconnecting", payload: { attempt: this.reconnectAttempts, nextDelayMs: delay } });
    this.reconnectTimer = window.setTimeout(() => {
      this.reconnectTimer = null;
      void this.reconnect();
    }, delay);
  }

  // 应用层心跳：浏览器 WebSocket 发不了协议级 ping，用轻量 RPC 代替。
  // 半开连接（例如僵尸网关进程接受连接但不响应）不会触发 onclose，只能靠心跳发现后强制关闭走重连。
  private startHeartbeat() {
    this.stopHeartbeat();
    this.heartbeatTimer = window.setInterval(() => {
      if (!this.socket || this.socket.readyState !== WebSocket.OPEN) return;
      void this.request("session.list", { limit: 1 }, HermesGateway.HEARTBEAT_TIMEOUT_MS).catch(() => {
        if (this.socket?.readyState === WebSocket.OPEN) this.socket.close();
      });
    }, HermesGateway.HEARTBEAT_INTERVAL_MS);
  }

  private stopHeartbeat() {
    if (this.heartbeatTimer !== null) {
      window.clearInterval(this.heartbeatTimer);
      this.heartbeatTimer = null;
    }
  }

  private async reconnect() {
    try {
      await this.connect();
      await this.reattachSessions();
      await this.resyncCompletions();
      this.reconnectAttempts = 0;
    } catch {
      this.scheduleReconnect();
    }
  }

  // 断线期间任务可能已在服务端结束：若会话不再活跃而客户端还挂着等待中的提交，
  // 主动结算并通知界面重拉历史（sync_state 的对应物），避免 submit() 永久悬挂。
  private async resyncCompletions() {
    if (this.completions.size === 0) return;
    for (const [sessionId, completion] of [...this.completions]) {
      try {
        const info = await this.request<{ is_active?: boolean; active?: boolean; busy?: boolean; running?: boolean; status?: string }>(
          "session.info",
          { session_id: sessionId },
          10_000,
        );
        const status = String(info.status ?? "").toLowerCase();
        const active = info.is_active ?? info.active ?? info.busy ?? info.running
          ?? (status ? /(?:active|running|busy|streaming)/.test(status) : true);
        if (!active) {
          this.completions.delete(sessionId);
          completion.resolve();
          this.emit({ type: "gateway.session_sync", sessionId, payload: {} });
        }
      } catch {
        // 无法确认状态时保持等待；任务若仍在运行，流式事件恢复后会正常结算。
      }
    }
  }

  private async reattachSessions() {
    if (this.reattaching || this.sessions.size === 0) return;
    this.reattaching = true;
    try {
      for (const [key, sessionId] of this.sessions) {
        const result = await this.request<{ session_id?: string; sessionId?: string }>("session.resume", {
          session_id: sessionId,
        });
        const resumedId = result.session_id ?? result.sessionId;
        if (resumedId) this.replaceSessionId(key, resumedId);
      }
    } finally {
      this.reattaching = false;
    }
  }

  async connect(): Promise<void> {
    if (this.socket?.readyState === WebSocket.OPEN) return;
    if (this.connecting) return this.connecting;
    this.connecting = (async () => {
      const config = await this.config();
      if (!config.ready || !config.gatewayUrl) throw new Error(config.message || "Hermes 内核尚未就绪。");
      await new Promise<void>((resolve, reject) => {
        const socket = new WebSocket(config.gatewayUrl!);
        const timeout = window.setTimeout(() => {
          socket.close();
          reject(new Error("连接 Hermes Agent 超时。"));
        }, 15_000);
        socket.onopen = () => {
          window.clearTimeout(timeout);
          this.socket = socket;
          this.reconnectAttempts = 0;
          this.startHeartbeat();
          this.emit({ type: "gateway.connected", payload: {} });
          resolve();
        };
        socket.onmessage = (message) => this.handleFrame(message.data);
        socket.onerror = () => {
          window.clearTimeout(timeout);
          reject(new Error("无法连接 Hermes Agent。"));
        };
        socket.onclose = () => {
          this.stopHeartbeat();
          if (this.socket === socket) this.socket = null;
          for (const { reject: rejectRequest, timer } of this.pending.values()) {
            window.clearTimeout(timer);
            rejectRequest(new Error("与 Hermes Agent 的连接已断开。"));
          }
          this.pending.clear();
          this.emit({ type: "gateway.disconnected", payload: {} });
          this.scheduleReconnect();
        };
      });
    })();
    try {
      await this.connecting;
    } finally {
      this.connecting = null;
    }
  }

  private handleFrame(raw: string) {
    let frame: { id?: string | number; result?: unknown; error?: { message?: string }; method?: string; params?: { type?: string; session_id?: string; payload?: Record<string, unknown> } };
    try {
      frame = JSON.parse(raw);
    } catch {
      return;
    }
    if (frame.id !== undefined) {
      const pending = this.pending.get(String(frame.id));
      if (!pending) return;
      this.pending.delete(String(frame.id));
      window.clearTimeout(pending.timer);
      if (frame.error) pending.reject(new Error(frame.error.message ?? "Hermes Agent 请求失败。"));
      else pending.resolve(frame.result);
      return;
    }
    if (frame.method === "event" && frame.params?.type) {
      this.emit({ type: frame.params.type, sessionId: frame.params.session_id, payload: frame.params.payload ?? {} });
    }
  }

  async request<T>(method: string, params: Record<string, unknown> = {}, timeoutMs = 120_000): Promise<T> {
    await this.connect();
    if (!this.socket || this.socket.readyState !== WebSocket.OPEN) throw new Error("Hermes Agent 未连接。");
    const id = `you-ai-${this.nextId++}`;
    return new Promise<T>((resolve, reject) => {
      const timer = window.setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`${method} 请求超时。`));
      }, timeoutMs);
      this.pending.set(id, { resolve: resolve as (value: unknown) => void, reject, timer });
      this.socket!.send(JSON.stringify({ jsonrpc: "2.0", id, method, params }));
    });
  }

  async ensureSession(key: string): Promise<string> {
    const existing = this.sessions.get(key);
    if (existing) return existing;
    const config = await this.config();
    const actionDirectory = await invoke<ActionDirectory>("get_action_directory").catch(() => ({ directory: null }));
    const result = await this.request<{ session_id?: string; sessionId?: string; stored_session_id?: string; storedSessionId?: string }>("session.create", {
      source: "desktop",
      cwd: actionDirectory.directory || config.defaultCwd,
      cols: 100,
    });
    const sessionId = result.session_id ?? result.sessionId;
    if (!sessionId) throw new Error("Hermes Agent 没有返回会话标识。");
    this.replaceSessionId(key, sessionId);
    const persistentId = result.stored_session_id ?? result.storedSessionId;
    if (persistentId) this.persistentSessions.set(key, persistentId);
    return sessionId;
  }

  async submit(
    key: string,
    text: string,
    onSessionReady?: (persistentSessionId: string) => void,
  ): Promise<string> {
    const sessionId = await this.ensureSession(key);
    const persistentSessionId = this.persistentSessions.get(key) ?? sessionId;
    onSessionReady?.(persistentSessionId);
    const finished = new Promise<void>((resolve, reject) => this.completions.set(sessionId, { resolve, reject }));
    await this.request("prompt.submit", { session_id: sessionId, text });
    await finished;
    return persistentSessionId;
  }

  async interrupt(key: string) {
    const sessionId = this.sessions.get(key);
    if (sessionId) await this.request("session.interrupt", { session_id: sessionId }, 10_000);
  }

  abandon(key: string, reason = "本轮 Agent 操作已停止。") {
    const sessionId = this.sessions.get(key);
    if (!sessionId) return;
    const completion = this.completions.get(sessionId);
    if (!completion) return;
    this.completions.delete(sessionId);
    completion.reject(new Error(reason));
  }

  async closeSession(key: string): Promise<void> {
    const sessionId = this.sessions.get(key);
    if (sessionId) await this.request("session.close", { session_id: sessionId });
  }

  async listSessions(): Promise<HermesSessionSummary[]> {
    const result = await this.request<{ sessions?: HermesSessionSummary[] }>("session.list", { limit: 200 });
    return Array.isArray(result.sessions) ? result.sessions : [];
  }

  async resumeSession(key: string, persistentSessionId: string): Promise<string> {
    const result = await this.request<{ session_id?: string; sessionId?: string; resumed?: string }>("session.resume", {
      session_id: persistentSessionId,
    });
    const sessionId = result.session_id ?? result.sessionId;
    if (!sessionId) throw new Error("Hermes Agent 没有返回可恢复的会话标识。");
    this.replaceSessionId(key, sessionId);
    const persistentId = result.resumed ?? persistentSessionId;
    this.persistentSessions.set(key, persistentId);
    return persistentId;
  }

  async getHistory(key: string): Promise<HermesHistoryMessage[]> {
    const sessionId = this.sessions.get(key);
    if (!sessionId) throw new Error("当前 Hermes 会话不存在。");
    const result = await this.request<{ messages?: HermesHistoryMessage[] }>("session.history", { session_id: sessionId });
    return Array.isArray(result.messages) ? result.messages : [];
  }

  async deleteSession(persistentSessionId: string): Promise<void> {
    await this.request("session.delete", { session_id: persistentSessionId });
  }

  async respondApproval(key: string, token: string, approved: boolean) {
    const sessionId = this.sessions.get(key);
    if (!sessionId) throw new Error("当前 Hermes 会话不存在。");
    await this.request("approval.respond", { session_id: sessionId, choice: approved ? "allow_once" : "deny", approval_id: token });
  }

  forgetSession(key: string) {
    this.sessions.delete(key);
    this.persistentSessions.delete(key);
  }
}

export const hermesGateway = new HermesGateway();

export function hermesGatewayAvailable() {
  return isTauri();
}
