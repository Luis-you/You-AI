import { invoke, isTauri } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import {
  MessageCircle,
  Mic,
  Plus,
  CircleAlert,
  CircleCheck,
  LoaderCircle,
  SendHorizontal,
  Settings2,
  Sparkles,
  Square,
  Trash2,
  VolumeX,
} from "lucide-react";
import {
  type FormEvent,
  type KeyboardEvent,
  memo,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { type AudioSettings, describeMicrophoneError } from "../audio/audioSettings";
import { MAX_PTT_DURATION_MS, PttRecorder } from "../audio/pttRecorder";
import { TtsPlayer, type TtsPlaybackState } from "../audio/ttsPlayer";
import { hermesGateway, type HermesHistoryMessage, type HermesSessionSummary } from "../hermes/gateway";
import { listHermesSessionRows } from "../hermes/dashboard";
import {
  buildMemoryAwarePrompt,
  buildScreenAwarePrompt,
  observeScreenForChat,
  requestsMemoryContext,
  requestsScreenObservation,
  visibleHermesUserText,
} from "../perception/chatPerception";
import { stopPerceptionSession } from "../perception/perceptionSettings";
import { AgentSettingsDialog } from "./AgentSettingsDialog";
import { ChatDiffViewer } from "./ChatDiffViewer";
import { ChatMarkdown } from "./ChatMarkdown";
import type { AvatarCue } from "./Live2DCanvas";

type PttTranscription = { content: string };
type AssistantToolApproval = {
  token: string;
  toolName: string;
  action: string;
  detail: string;
};
type ConversationRecord = {
  id: string;
  title: string;
  preview: string;
  startedAt: number;
  messageCount: number;
};
type ChatDiff = {
  id: string;
  title: string;
  diff: string;
};
type ChatMessage = {
  id: string;
  role: "user" | "assistant" | "agent" | "approval" | "error" | "cron";
  content: string;
  approval?: AssistantToolApproval;
  activity?: ToolActivity;
  diffs?: ChatDiff[];
  pendingLabel?: string;
};
type ToolActivityStatus = "running" | "completed" | "failed";
type ToolActivity = {
  status: ToolActivityStatus;
  tools: Array<{ name: string; count: number; failed: boolean }>;
  eventCount: number;
  startedAt: number;
  completedAt?: number;
};
type ActiveToolActivity = {
  requestId: string;
  tools: Map<string, { name: string; count: number; failed: boolean }>;
  eventCount: number;
  startedAt: number;
};
type SharedConversation = {
  conversationId: string | null;
  isStreaming: boolean;
};
type ChatSnapshot = {
  conversationId: string;
  messages: ChatMessage[];
  isStreaming: boolean;
};

type CronReminder = {
  jobId: string;
  jobName: string;
  prompt: string;
  scheduledAtMs: number;
};
type ChatPanelProps = {
  variant?: "quick" | "detail";
  clickThrough?: boolean;
  onAvatarCueChange: (cue: AvatarCue) => void;
  onSpeechLevelChange: (level: number | null) => void;
  /** 桌宠窗口（quick 变体）每轮回复完成后回调压缩文案，用于气泡展示。 */
  onPetReply?: (text: string) => void;
  /** 桌宠窗口（quick 变体）提交/回复失败时回调错误文案（quick 无消息流，必须可见呈现）。 */
  onPetError?: (text: string) => void;
};
const STALL_NOTICE_MS = 45_000;

const createRequestId = () =>
  typeof crypto.randomUUID === "function"
    ? crypto.randomUUID()
    : "chat-" + Date.now() + "-" + Math.random().toString(36).slice(2);

function describeFailure(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  return message || "这次没有顺利收到回复，请检查网络或模型设置后再试。";
}

// 运行时注入的内部通知（给 agent 看，不是用户消息），历史里要滤掉，否则渲染成蓝色用户气泡。
// 覆盖 process_registry.py format_process_notification 的全部变体：
// [IMPORTANT: ...]（后台进程完成/被杀/丢失、watch 命中、watch 停用）与 [ASYNC DELEGATION ... COMPLETE]（子代理结果回注）。
const BACKGROUND_TASK_NOTICE = /^\[(?:IMPORTANT:|ASYNC DELEGATION(?: BATCH)? COMPLETE\b)/i;

function asConversation(record: HermesSessionSummary): ConversationRecord {
  const preview = visibleHermesUserText(record.preview).trim();
  return {
    id: record.id,
    title: record.title,
    preview: BACKGROUND_TASK_NOTICE.test(preview) ? "" : preview,
    startedAt: record.started_at,
    messageCount: record.message_count,
  };
}

function toChatMessages(history: HermesHistoryMessage[]): ChatMessage[] {
  return history.flatMap((message, index) => {
    const rawContent = String(message.text ?? "");
    const content = (message.role === "user" ? visibleHermesUserText(rawContent) : splitSpeechMarker(rawContent).body).trim();
    if (!content) return [];
    if (message.role === "user" && BACKGROUND_TASK_NOTICE.test(content)) return [];
    const role = message.role === "user"
      ? "user"
      : message.role === "assistant"
        ? "assistant"
        : "agent";
    return [{ id: `history-${index}`, role, content }];
  });
}

function conversationTitle(conversation: ConversationRecord): string {
  return conversation.title.trim() || conversation.preview.trim() || "未命名对话";
}

function conversationTime(timestamp: number): string {
  if (!timestamp) return "";
  const date = new Date(timestamp * 1000);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleString("zh-CN", { month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit" });
}

function toolActivityName(payload: Record<string, unknown>) {
  const raw = String(payload.name ?? payload.tool_name ?? payload.tool ?? payload.label ?? "工具调用").trim();
  const normalized = raw.toLowerCase().replace(/[\s-]+/g, "_");
  const names: Record<string, string> = {
    terminal: "本机命令", command: "本机命令", shell: "本机命令",
    write_file: "写入文件", read_file: "读取文件", search_files: "查找文件",
    process: "管理进程", browser: "浏览网页", web_search: "搜索网页",
  };
  return names[normalized] ?? (raw.replace(/[_-]+/g, " ") || "工具调用");
}

function toolActivityKey(payload: Record<string, unknown>, name: string) {
  const id = String(payload.tool_call_id ?? payload.call_id ?? payload.invocation_id ?? payload.id ?? "").trim();
  return id ? `${name}:${id}` : name;
}

function isFailedToolEvent(eventType: string, payload: Record<string, unknown>) {
  const status = String(payload.status ?? payload.state ?? "").toLowerCase();
  return /(?:error|fail|denied|cancel)/.test(eventType.toLowerCase()) || /^(?:error|failed|denied|cancelled)$/.test(status);
}

function startsToolInvocation(eventType: string) {
  return /(?:start|call|invoke|request)/.test(eventType.toLowerCase());
}

function formatElapsed(milliseconds: number) {
  const seconds = Math.max(0, Math.floor(milliseconds / 1_000));
  if (seconds < 60) return `${seconds} 秒`;
  return `${Math.floor(seconds / 60)} 分 ${seconds % 60} 秒`;
}

const MemoizedChatMarkdown = memo(ChatMarkdown);

// diff 内容只在用户展开 <details> 时才解析渲染。
// 创建整个项目的会话会产生几十段全文件 diff，全部隐藏渲染曾把 WebView2 内存打爆（Out of Memory）。
function LazyDiffDetails({ diffs }: { diffs: ChatDiff[] }) {
  const [open, setOpen] = useState(false);
  return (
    <details
      className="chat-diff-block"
      onToggle={(event) => setOpen((event.target as HTMLDetailsElement).open)}
    >
      <summary>查看代码改动（{diffs.length} 处）</summary>
      {open && diffs.map((entry) => <ChatDiffViewer key={entry.id} title={entry.title} diff={entry.diff} />)}
    </details>
  );
}

const SPEECH_DIRECT_LIMIT = 120;
const SPEECH_MARKER_OPEN = "[YOU_AI_SPEECH]";
const SPEECH_MARKER_CLOSE = "[/YOU_AI_SPEECH]";

// 模型偶发的标记变体统一归一：[YOU_AI-SPEECH]（连字符）按 [YOU_AI_SPEECH]（下划线）处理，
// 避免变体格式导致整条回复的标记字面量裸露在气泡/正文里。
function normalizeSpeechMarkerText(text: string): string {
  return text.replace(/YOU_AI-SPEECH/g, "YOU_AI_SPEECH");
}

// 显示层兜底：正文里残留的标记字面量一律剥掉（流式期间未闭合、模型写错格式等），
// 防止 [YOU_AI_SPEECH] 这类字面量出现在气泡、聊天正文或 TTS 播报中。
function stripMarkerLiterals(text: string): string {
  return text.replace(/\[\/?YOU_AI_SPEECH\]/g, "");
}

// 主模型按 SOUL 规则在回复开头输出 [YOU_AI_SPEECH]播报文案[/YOU_AI_SPEECH]，
// 标记闭合即可提前触发 TTS（正文还在生成），显示层则只保留正文。
function splitSpeechMarker(text: string): { speech: string | null; body: string } {
  const trimmed = normalizeSpeechMarkerText(text).trimStart();
  if (SPEECH_MARKER_OPEN.startsWith(trimmed)) return { speech: null, body: "" };
  if (!trimmed.startsWith(SPEECH_MARKER_OPEN)) return { speech: null, body: stripMarkerLiterals(trimmed) };
  const closeIndex = trimmed.indexOf(SPEECH_MARKER_CLOSE);
  if (closeIndex === -1) {
    // 未闭合标记是模型格式错误，两种变体：
    // ① 把闭合标签写成开头标签（[YOU_AI_SPEECH]…[YOU_AI_SPEECH]）：开头标记后
    //    120 字内再次出现 [YOU_AI_SPEECH] 时，把它当作实际的闭合位置，
    //    避免语音文案里带上 [YOU_AI_SPEECH] 字面量被 TTS 念成字母；
    // ② 完全没写闭合：首段很短且后面有空行时按「漏写闭合」处理（第一段当语音文案）；
    //    否则把剩余内容当正文显示，绝不能返回空 body 让整条回复不可见。
    const secondOpen = trimmed.indexOf(SPEECH_MARKER_OPEN, SPEECH_MARKER_OPEN.length);
    if (secondOpen !== -1 && secondOpen <= SPEECH_DIRECT_LIMIT) {
      const speech = trimmed.slice(SPEECH_MARKER_OPEN.length, secondOpen).trim();
      const body = trimmed.slice(secondOpen + SPEECH_MARKER_OPEN.length).replace(/^\s+/, "");
      return { speech: stripMarkerTokens(speech), body: stripMarkerLiterals(body) };
    }
    const rest = trimmed.slice(SPEECH_MARKER_OPEN.length).replace(/^\s+/, "");
    const paragraphBreak = rest.search(/\n\s*\n/);
    if (paragraphBreak > 0 && paragraphBreak <= SPEECH_DIRECT_LIMIT) {
      const speech = rest.slice(0, paragraphBreak).trim();
      const body = rest.slice(paragraphBreak).replace(/^\s+/, "");
      return { speech: stripMarkerTokens(speech), body: stripMarkerLiterals(body) };
    }
    return { speech: null, body: stripMarkerLiterals(rest) };
  }
  const speech = trimmed.slice(SPEECH_MARKER_OPEN.length, closeIndex).trim();
  const body = trimmed.slice(closeIndex + SPEECH_MARKER_CLOSE.length).replace(/^\s+/, "");
  return { speech: stripMarkerTokens(speech), body: stripMarkerLiterals(body) };
}

// 防御性清理：语音文案尾部残留的标记字面量（[YOU_AI_SPEECH] / [/YOU_AI_SPEECH]）
// 会被 TTS 念成字母，一律剥掉。
function stripMarkerTokens(speech: string): string {
  return speech.replace(/\[\/?YOU_AI[-_]?SPEECH\]\s*$/g, "").trim();
}

// 按 Unicode 码点截断（避免切碎 emoji 代理对），超长加省略号。
function truncateCodePoints(text: string, limit: number): string {
  const units = Array.from(text);
  return units.length > limit ? `${units.slice(0, limit).join("")}…` : text;
}

// 桌宠气泡文案：优先用语音播报文案（覆盖关键结论），无标记时清洗正文；
// 均按 80 字截断，详细内容引导去聊天窗查看。
function petBubbleText(reply: string): string | null {
  const trimmed = reply.trim();
  if (!trimmed) return null;
  const marker = splitSpeechMarker(trimmed);
  if (marker.speech) return truncateCodePoints(marker.speech, 80);
  // 未闭合标记且无正文（裸 [YOU_AI_SPEECH]）时回退原文会带出标记字面量，剥掉后再用。
  const rawFallback = stripMarkerLiterals((marker.body || trimmed).replace(SPEECH_MARKER_OPEN, "")).trim();
  if (!rawFallback) return null;
  const cleaned = cleanReplyForSpeech(rawFallback).trim();
  if (!cleaned) return null;
  return truncateCodePoints(cleaned, 80);
}

function cleanReplyForSpeech(text: string): string {
  let value = normalizeSpeechMarkerText(text);
  // 标记字面量先剥掉，防止模型把 [YOU_AI_SPEECH] 之类写进正文被 TTS 念成字母。
  value = stripMarkerLiterals(value);
  value = value.replace(/```[\s\S]*?```/g, "，一段代码，");
  value = value.replace(/`([^`]*)`/g, "$1");
  value = value.replace(/!\[[^\]]*\]\([^)]*\)/g, "");
  value = value.replace(/\[([^\]]+)\]\([^)]*\)/g, "$1");
  value = value.replace(/https?:\/\/\S+/g, "链接");
  // 播报兜底：模型偶尔仍会往语音文案里塞路径/命令/文件名，朗读出来非常奇怪，统一换成口语代称。
  value = value.replace(/[A-Za-z]:\\[^\s，。；、：""''（）()]+/g, "这个目录");
  value = value.replace(/(?<![\w:/])\/(?:[\w.-]+\/)+[\w.-]+/g, "这个目录");
  value = value.replace(/\b(?:npm|pnpm|yarn|bun|cargo|pip|uv|git|node|python)\s+(?:run|install|build|test|add|exec|init|create)?\s*[\w@/.-]*/gi, "相关命令");
  value = value.replace(/\b[\w.-]+\.(?:exe|bat|cmd|ps1|sh|py|jsx?|tsx?|json|ya?ml|toml|html?|css|less|s[ac]ss|md|txt|log|zip|tar|gz|7z|rar|png|jpe?g|gif|webp|svg|mp[34]|wav|ogg|pdf|docx?|xlsx?|pptx?|csv|ini|cfg|lock|rs|go|java|kt|c|h|cpp|hpp|vue|sql|db)\b/gi, "文件");
  value = value.replace(/^\s*\|.*\|\s*$/gm, "");
  value = value.replace(/^\s{0,3}#{1,6}\s+/gm, "");
  value = value.replace(/^\s{0,3}>\s?/gm, "");
  value = value.replace(/\*\*([^*]+)\*\*/g, "$1");
  value = value.replace(/\*([^*]+)\*/g, "$1");
  value = value.replace(/<[^>]+>/g, "");
  value = value.replace(/^\s*[-*+]\s+/gm, "");
  value = value.replace(/^\s*\d+\.\s+/gm, "");
  value = value.replace(/-{3,}/g, "");
  return value.replace(/\s+/g, " ").trim();
}

export function ChatPanel({
  variant = "quick",
  clickThrough = false,
  onAvatarCueChange,
  onSpeechLevelChange,
  onPetReply,
  onPetError,
}: ChatPanelProps) {
  const [draft, setDraft] = useState("");
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  // 桌面端自行投递的定时提醒气泡：纯 UI 呈现，不写 Hermes 历史，
  // 历史刷新/会话切换后仍保留在本窗口。
  const [cronBubbles, setCronBubbles] = useState<ChatMessage[]>([]);
  const [conversations, setConversations] = useState<ConversationRecord[]>([]);
  const [activeConversationId, setActiveConversationId] = useState<string | null>(null);
  const [activeRequestId, setActiveRequestId] = useState<string | null>(null);
  const [lastProgressAt, setLastProgressAt] = useState<number | null>(null);
  const [clock, setClock] = useState(Date.now());
  const [isInterrupting, setIsInterrupting] = useState(false);
  const [isHistoryLoading, setIsHistoryLoading] = useState(true);
  const [historyError, setHistoryError] = useState<string | null>(null);
  const [voiceState, setVoiceState] = useState<"idle" | "recording" | "transcribing">("idle");
  const [voiceError, setVoiceError] = useState<string | null>(null);
  const [ttsState, setTtsState] = useState<TtsPlaybackState>("idle");
  const [ttsError, setTtsError] = useState<string | null>(null);
  const [conversationToDelete, setConversationToDelete] = useState<ConversationRecord | null>(null);
  const [isDeletingConversation, setIsDeletingConversation] = useState(false);
  const [deleteConversationError, setDeleteConversationError] = useState<string | null>(null);
  const [quickApproval, setQuickApproval] = useState<AssistantToolApproval | null>(null);
  const [approvalError, setApprovalError] = useState<string | null>(null);
  const [agentSettingsOpen, setAgentSettingsOpen] = useState(false);
  const [sharedConversationId, setSharedConversationId] = useState<string | null>(null);
  const [sharedConversationStreaming, setSharedConversationStreaming] = useState(false);
  const [connectionIssue, setConnectionIssue] = useState<string | null>(null);
  const feedRef = useRef<HTMLDivElement>(null);
  const stickToBottomRef = useRef(true);
  const activeRequestIdRef = useRef<string | null>(null);
  // 本轮请求对应的 Hermes 会话 id（submit 回调时记录）：complete 事件携带
  // sessionId，可据此识别迟到的旧请求事件，防止旧回复被喂进气泡。
  const activeRequestSessionIdRef = useRef<string | null>(null);
  const activeConversationIdRef = useRef<string | null>(null);
  const selectionInFlightRef = useRef(false);
  const activeReplyTextRef = useRef("");
  const speechMarkerHandledRef = useRef<string | null>(null);
  const streamFlushTimerRef = useRef<number | null>(null);
  const toolActivityRef = useRef<ActiveToolActivity | null>(null);
  const hermesSessionKeyRef = useRef(`chat-${createRequestId()}`);
  const recorderRef = useRef<PttRecorder | null>(null);
  const ttsPlayerRef = useRef<TtsPlayer | null>(null);
  const speechGenerationRef = useRef(0);
  const avatarCueTimerRef = useRef<number | null>(null);
  const pttHeldRef = useRef(false);
  const pttTimeoutRef = useRef<number | null>(null);
  const screenObservationRequestRef = useRef<string | null>(null);
  const currentUserMessageRef = useRef<string>("");
  const nativeRuntime = isTauri();
  const isStreaming = activeRequestId !== null;
  const silenceMs = lastProgressAt === null ? 0 : Math.max(0, clock - lastProgressAt);
  const showStallNotice = isStreaming && silenceMs >= STALL_NOTICE_MS;
  const isChatUnavailable = clickThrough || isHistoryLoading || historyError !== null;

  const clearAvatarCueTimer = useCallback(() => {
    if (avatarCueTimerRef.current !== null) {
      window.clearTimeout(avatarCueTimerRef.current);
      avatarCueTimerRef.current = null;
    }
  }, []);

  const showTransientAvatarCue = useCallback((cue: AvatarCue) => {
    clearAvatarCueTimer();
    onAvatarCueChange(cue);
    avatarCueTimerRef.current = window.setTimeout(() => {
      avatarCueTimerRef.current = null;
      if (activeRequestIdRef.current === null) onAvatarCueChange("idle");
    }, 1_400);
  }, [clearAvatarCueTimer, onAvatarCueChange]);

  useEffect(() => () => clearAvatarCueTimer(), [clearAvatarCueTimer]);

  const refreshConversations = useCallback(async () => {
    if (!nativeRuntime) {
      setConversations([]);
      return;
    }
    try {
      setConversations((await hermesGateway.listSessions()).map(asConversation));
      setHistoryError(null);
    } catch (error) {
      setConversations([]);
      setHistoryError(describeFailure(error));
    }
  }, [nativeRuntime]);

  useEffect(() => {
    if (!nativeRuntime) {
      setIsHistoryLoading(false);
      return;
    }
    setIsHistoryLoading(true);
    void refreshConversations().finally(() => setIsHistoryLoading(false));
  }, [nativeRuntime, refreshConversations]);

  useEffect(() => {
    if (!nativeRuntime) return;
    let disposed = false;
    let stopListening: (() => void) | undefined;
    void listen<{ phase?: string }>("hermes-runtime-status", ({ payload }) => {
      if (!disposed && payload.phase === "ready") {
        void refreshConversations();
      }
    }).then((unlisten) => {
      if (disposed) unlisten();
      else stopListening = unlisten;
    });
    return () => {
      disposed = true;
      stopListening?.();
    };
  }, [nativeRuntime, refreshConversations]);

  useEffect(() => {
    if (!nativeRuntime) return;

    const player = new TtsPlayer({
      onStateChange: (state) => {
        setTtsState(state);
        if (state === "playing") {
          clearAvatarCueTimer();
          onAvatarCueChange("speaking");
        } else if (state === "idle" && activeRequestIdRef.current === null) {
          onAvatarCueChange("idle");
        }
      },
      onSpeechLevelChange,
      onError: setTtsError,
    });
    ttsPlayerRef.current = player;
    return () => {
      speechGenerationRef.current += 1;
      player.dispose();
      if (ttsPlayerRef.current === player) {
        ttsPlayerRef.current = null;
      }
    };
  }, [nativeRuntime, onAvatarCueChange, onSpeechLevelChange]);

  useEffect(() => {
    if (!isStreaming || lastProgressAt === null) return;
    setClock(Date.now());
    const timer = window.setInterval(() => setClock(Date.now()), 1_000);
    return () => window.clearInterval(timer);
  }, [isStreaming, lastProgressAt]);

  useEffect(() => {
    if (!nativeRuntime || variant !== "quick" || !activeConversationId) return;
    void emit<ChatSnapshot>("hermes-chat-snapshot", {
      conversationId: activeConversationId,
      messages,
      isStreaming,
    });
  }, [activeConversationId, isStreaming, messages, nativeRuntime, variant]);

  useEffect(() => {
    if (!nativeRuntime) return;

    const unsubscribe = hermesGateway.onEvent((event) => {
      // 连接层事件与具体请求无关，即使空闲也要处理（横幅提示 + 断线重同步）。
      if (event.type === "gateway.reconnecting" || event.type === "gateway.disconnected") {
        const attempt = Number(event.payload.attempt ?? 0);
        setConnectionIssue(attempt > 1 ? `与阿洛娜的连接中断，正在重连（第 ${attempt} 次）…` : "与阿洛娜的连接中断，正在重连…");
        return;
      }
      if (event.type === "gateway.connected") {
        setConnectionIssue(null);
        return;
      }
      if (event.type === "gateway.session_sync") {
        // 断线期间服务端已完成的任务以历史记录为准，延迟片刻等 send() 收尾再重拉。
        window.setTimeout(() => {
          if (activeRequestIdRef.current !== null) return;
          void hermesGateway.getHistory(hermesSessionKeyRef.current)
            .then((history) => {
              const next = toChatMessages(history);
              setMessages((current) =>
                current.length === next.length &&
                current.every((message, index) => {
                  const incoming = next[index];
                  return message.role === incoming.role && message.content === incoming.content;
                })
                  ? current
                  : next,
              );
              void refreshConversations();
            })
            .catch(() => {});
        }, 600);
        return;
      }
      if (activeRequestIdRef.current === null) return;
      if (event.type === "message.complete") {
        void invoke("diag_frontend_log", {
          message: `message.complete replyLen=${activeReplyTextRef.current.trim().length}`,
        }).catch(() => {});
      }
      const requestId = activeRequestIdRef.current;
      if (event.type !== "gateway.connected" && event.type !== "gateway.disconnected") {
        setLastProgressAt(Date.now());
      }
      const updateToolActivity = (status: "running" | "completed" | "failed") => {
        const activity = toolActivityRef.current;
        if (!activity || activity.requestId !== requestId) return;
        const effectiveStatus = status === "completed" && Array.from(activity.tools.values()).some((tool) => tool.failed)
          ? "failed"
          : status;
        const structuredActivity: ToolActivity = {
          status: effectiveStatus,
          tools: Array.from(activity.tools.values()),
          eventCount: activity.eventCount,
          startedAt: activity.startedAt,
          completedAt: effectiveStatus === "running" ? undefined : Date.now(),
        };
        const id = `tool-${requestId}`;
        setMessages((current) => {
          const index = current.findIndex((message) => message.id === id);
          if (index === -1) return [...current, { id, role: "agent", content: "", activity: structuredActivity }];
          return current.map((message) => message.id === id ? { ...message, activity: structuredActivity } : message);
        });
      };
      if (event.type === "message.delta") {
        const content = String(event.payload.delta ?? event.payload.content ?? event.payload.text ?? "");
        if (!content) return;
        activeReplyTextRef.current += content;
        const marker = splitSpeechMarker(activeReplyTextRef.current);
        if (marker.speech && speechMarkerHandledRef.current !== requestId) {
          speechMarkerHandledRef.current = requestId;
          void speakReply(marker.speech);
        }
        // 长回复的 token 级 delta 全量刷新会让 react-markdown 反复解析整个文档，
        // 曾在网页搜索长回复时把 WebView2 渲染进程压到 OOM。120ms 节流刷新。
        if (streamFlushTimerRef.current === null) {
          streamFlushTimerRef.current = window.setTimeout(() => {
            streamFlushTimerRef.current = null;
            const currentRequestId = activeRequestIdRef.current;
            if (!currentRequestId) return;
            const body = splitSpeechMarker(activeReplyTextRef.current).body;
            setMessages((current) => current.map((message) =>
              message.id === "assistant-" + currentRequestId ? { ...message, content: body } : message,
            ));
          }, 120);
        }
        return;
      }
      if (event.type === "message.complete") {
        const terminalStatus = String(event.payload.status ?? "").toLowerCase();
        const failed = /^(?:error|failed|denied|cancelled|interrupted)$/.test(terminalStatus);
        updateToolActivity(failed ? "failed" : "completed");
        if (streamFlushTimerRef.current !== null) {
          window.clearTimeout(streamFlushTimerRef.current);
          streamFlushTimerRef.current = null;
          const body = splitSpeechMarker(activeReplyTextRef.current).body;
          setMessages((current) => current.map((message) =>
            message.id === "assistant-" + requestId ? { ...message, content: body } : message,
          ));
        }
        // Hermes may intentionally suppress token deltas for short answers and
        // deliver the entire reply in the terminal event.
        const content = String(event.payload.text ?? event.payload.content ?? event.payload.message ?? "");
        if (content && !activeReplyTextRef.current) {
          activeReplyTextRef.current = content;
          const marker = splitSpeechMarker(content);
          const body = marker.body;
          setMessages((current) => current.map((message) =>
            message.id === "assistant-" + requestId ? { ...message, content: body } : message,
          ));
        }
        // 兜底播报：流式期间 speech 为 null 的两种情况——① 短回复由 Hermes 在 complete
        // 事件整包下发（无 delta 流，标记从未被流式解析到）；② 模型漏写闭合标签
        // （回复以 [YOU_AI_SPEECH] 开头但从未闭合）。complete 时文本已完整：
        // 有闭合标签播标记内文案；未闭合且剩余内容是一句 ≤120 字短句则整句视为语音文案。
        if (speechMarkerHandledRef.current !== requestId && !failed) {
          const raw = activeReplyTextRef.current.trimStart();
          if (raw.startsWith(SPEECH_MARKER_OPEN)) {
            const closeIndex = raw.indexOf(SPEECH_MARKER_CLOSE);
            if (closeIndex !== -1) {
              const speech = raw.slice(SPEECH_MARKER_OPEN.length, closeIndex).trim();
              if (speech) {
                speechMarkerHandledRef.current = requestId;
                void speakReply(speech);
              }
            } else {
              const rest = raw.slice(SPEECH_MARKER_OPEN.length).trim();
              if (rest.length > 0 && rest.length <= SPEECH_DIRECT_LIMIT && !/\n\s*\n/.test(rest)) {
                speechMarkerHandledRef.current = requestId;
                void speakReply(rest);
              }
            }
          }
        }
        const reply = activeReplyTextRef.current.trim();
        if (reply) {
          void invoke("appraise_agent_reply", { assistantReply: reply });
          if (!failed) {
            void invoke("extract_memory_candidates", {
              input: {
                hermesSessionId: hermesSessionKeyRef.current,
                userText: currentUserMessageRef.current,
                assistantReply: reply,
              },
            });
          }
        } else if (!failed) {
          // 模型端空完成（如 429 限流三轮重试耗尽后端到端零内容）：不能无声无息，
          // 把等待气泡换成可操作的错误提示，引导用户稍后重发。
          const emptyReplyText = "本轮没有收到回复：模型端调用失败（可能是限流或网络波动）。请稍后重发一次，通常等几十秒即可恢复。";
          setMessages((current) => current.map((message) =>
            message.id === "assistant-" + requestId && !message.content
              ? { ...message, role: "error" as const, content: emptyReplyText }
              : message,
          ));
          if (variant === "quick" && onPetError) {
            onPetError(emptyReplyText);
          }
        }
        if (variant === "quick" && onPetReply && !failed) {
          // 桌宠气泡：回复完成后把压缩文案交给桌宠窗口显示（优先语音播报文案）。
          // 会话身份守卫：取消旧请求后迟到的成功态 complete（sessionId 不匹配）
          // 属于旧请求，不喂气泡，避免显示过期内容。
          const eventSessionId = event.sessionId;
          if (!eventSessionId || eventSessionId === activeRequestSessionIdRef.current) {
            const bubbleText = petBubbleText(activeReplyTextRef.current);
            if (bubbleText) onPetReply(bubbleText);
          }
        }
        showTransientAvatarCue(failed ? "frustrated" : "completed");
        return;
      }
      if (event.type.startsWith("tool.")) {
        const name = toolActivityName(event.payload);
        const key = toolActivityKey(event.payload, name);
        const failed = isFailedToolEvent(event.type, event.payload);
        const activity = toolActivityRef.current;
        if (!activity || activity.requestId !== requestId) {
          toolActivityRef.current = {
            requestId,
            tools: new Map([[key, { name, count: 1, failed }]]),
            eventCount: 1,
            startedAt: Date.now(),
          };
        } else {
          const previous = activity.tools.get(key);
          if (previous) {
            activity.tools.set(key, {
              ...previous,
              count: key === name && startsToolInvocation(event.type) ? previous.count + 1 : previous.count,
              failed: previous.failed || failed,
            });
          } else {
            activity.tools.set(key, { name, count: 1, failed });
          }
          activity.eventCount += 1;
        }
        const hasFailedTool = Array.from(toolActivityRef.current?.tools.values() ?? []).some((tool) => tool.failed);
        updateToolActivity(hasFailedTool ? "failed" : "running");
        onAvatarCueChange(hasFailedTool ? "frustrated" : "focused");
        // tool.complete 的 inline_diff 是服务端基于写入前快照生成的统一 diff，直接渲染成代码改动卡片。
        if (event.type === "tool.complete" && typeof event.payload.inline_diff === "string") {
          let diffText = event.payload.inline_diff.replace(/\x1b\[[0-9;]*m/g, "").trim();
          // 新建文件的 diff 会包含全文，行数无上限；截断到 1500 行，防止单次渲染/存储失控。
          const MAX_DIFF_LINES = 1500;
          const diffLineCount = diffText.split("\n").length;
          if (diffLineCount > MAX_DIFF_LINES) {
            diffText = diffText.split("\n").slice(0, MAX_DIFF_LINES).join("\n")
              + `\n…（diff 共 ${diffLineCount} 行，仅展示前 ${MAX_DIFF_LINES} 行）`;
          }
          if (diffText) {
            const args = (event.payload.args ?? {}) as Record<string, unknown>;
            const filePath = String(args.path ?? args.file ?? args.file_path ?? "").trim();
            const diffEntry: ChatDiff = {
              id: `diff-${String(event.payload.tool_id ?? event.payload.tool_call_id ?? Date.now())}`,
              title: filePath ? `${name} · ${filePath}` : name,
              diff: diffText,
            };
            const targetId = "assistant-" + requestId;
            setMessages((current) => {
              const index = current.findIndex((message) => message.id === targetId);
              if (index === -1) {
                return [...current, { id: targetId, role: "assistant", content: "", diffs: [diffEntry] }];
              }
              return current.map((message) =>
                message.id === targetId ? { ...message, diffs: [...(message.diffs ?? []), diffEntry] } : message,
              );
            });
          }
        }
        return;
      }
      if (event.type === "error") {
        updateToolActivity("failed");
        onAvatarCueChange("frustrated");
        return;
      }
      if (event.type === "approval.request") {
        const token = String(event.payload.approval_id ?? event.payload.id ?? event.payload.token ?? "");
        if (!token) return;
        const action = String(event.payload.action ?? event.payload.title ?? "需要确认的操作");
        const detail = String(event.payload.detail ?? event.payload.description ?? "");
        const approval = { token, toolName: String(event.payload.tool_name ?? "tool"), action, detail };
        setMessages((current) => [...current, { id: `approval-${token}`, role: "approval", content: action, approval }]);
        setQuickApproval(approval);
        onAvatarCueChange("focused");
      }
    });
    return () => {
      unsubscribe();
      if (streamFlushTimerRef.current !== null) {
        window.clearTimeout(streamFlushTimerRef.current);
        streamFlushTimerRef.current = null;
      }
    };
  }, [nativeRuntime, onAvatarCueChange]);

  useEffect(() => {
    if (!nativeRuntime || variant !== "detail") return;
    let disposed = false;
    const unlisteners: Array<() => void> = [];
    void invoke<SharedConversation>("get_active_hermes_conversation")
      .then((snapshot) => {
        if (!disposed) {
          setSharedConversationId(snapshot.conversationId);
          setSharedConversationStreaming(snapshot.isStreaming);
        }
      })
      .catch(() => {});
    void listen<SharedConversation>("hermes-conversation-selected", ({ payload }) => {
      if (!disposed && payload.conversationId) {
        setSharedConversationId(payload.conversationId);
        setSharedConversationStreaming(payload.isStreaming);
      }
    }).then((stopListening) => {
      if (disposed) stopListening();
      else unlisteners.push(stopListening);
    });
    void listen<ChatSnapshot>("hermes-chat-snapshot", ({ payload }) => {
      if (!disposed) {
        setSharedConversationId(payload.conversationId);
        setSharedConversationStreaming(payload.isStreaming);
        // 桌宠运行中的快照用于实时展示；非流式快照只在同一会话时应用，
        // 避免覆盖本窗口正在浏览的其他历史会话。
        if (payload.isStreaming || payload.conversationId === activeConversationIdRef.current) {
          setMessages(payload.messages);
        }
      }
    }).then((stopListening) => {
      if (disposed) stopListening();
      else unlisteners.push(stopListening);
    });
    return () => {
      disposed = true;
      unlisteners.forEach((stopListening) => stopListening());
    };
  }, [nativeRuntime, variant]);

  // 定时提醒投递：详细窗口插入「定时提醒」气泡；桌宠窗口（quick）负责语音播报。
  useEffect(() => {
    if (!nativeRuntime) return;
    let disposed = false;
    void listen<CronReminder>("cron-reminder", ({ payload }) => {
      if (disposed) return;
      const text = payload.prompt.trim();
      if (!text) return;
      if (variant === "detail") {
        const id = `cron-${payload.jobId}-${payload.scheduledAtMs}`;
        setCronBubbles((current) =>
          current.some((message) => message.id === id)
            ? current
            : [...current, { id, role: "cron", content: text }],
        );
        stickToBottomRef.current = true;
      } else {
        void speakReply(text);
      }
    }).then((unlisten) => {
      if (disposed) unlisten();
    });
    return () => {
      disposed = true;
    };
  }, [nativeRuntime, variant]);

  // WebView 崩溃/整页重载会中断 submit 的 finally，把 Rust 侧的 isStreaming 永久卡在 true，
  // 进而挡住下方历史轮询（sharedConversationStreaming 条件），回复就再也刷不出来。
  // 本地空闲时定期用 REST 查服务端会话真实状态：不活跃即判定标记过期并清除。
  useEffect(() => {
    if (!nativeRuntime || variant !== "detail" || !sharedConversationStreaming || isStreaming || !activeConversationId) return;
    let disposed = false;
    const clearStaleStreamingFlag = async () => {
      try {
        const rows = await listHermesSessionRows(200);
        const row = rows.find((item) => item.id === activeConversationId);
        if (!disposed && row && !row.is_active) {
          setSharedConversationStreaming(false);
          void invoke("select_active_hermes_conversation", { conversationId: activeConversationId, isStreaming: false });
        }
      } catch {
        // 查不到状态时保守不动，等待下一轮复查。
      }
    };
    const firstCheck = window.setTimeout(() => void clearStaleStreamingFlag(), 1_500);
    const recheck = window.setInterval(() => void clearStaleStreamingFlag(), 15_000);
    return () => {
      disposed = true;
      window.clearTimeout(firstCheck);
      window.clearInterval(recheck);
    };
  }, [activeConversationId, isStreaming, nativeRuntime, sharedConversationStreaming, variant]);

  const respondToToolApproval = useCallback(async (approval: AssistantToolApproval, approved: boolean) => {
    setApprovalError(null);
    setQuickApproval((current) => current?.token === approval.token ? null : current);
    setMessages((current) => current.map((message) =>
      message.approval?.token === approval.token
        ? { ...message, role: "agent", approval: undefined, content: approved ? `已允许：${approval.action}` : `已拒绝：${approval.action}` }
        : message,
    ));
    try {
      await hermesGateway.respondApproval(hermesSessionKeyRef.current, approval.token, approved);
    } catch (error) {
      setApprovalError(describeFailure(error));
    }
  }, []);


  const stopPtt = useCallback(async () => {
    if (pttTimeoutRef.current !== null) {
      window.clearTimeout(pttTimeoutRef.current);
      pttTimeoutRef.current = null;
    }
    const recording = await recorderRef.current?.stop();
    if (!recording) return;

    setVoiceState("transcribing");
    try {
      const transcription = await invoke<PttTranscription>("transcribe_ptt", {
        input: { requestId: createRequestId(), pcm: Array.from(recording.pcm) },
      });
      setDraft((current) => (current ? current + "\n" + transcription.content : transcription.content));
    } catch (error) {
      setVoiceError(describeFailure(error));
    } finally {
      setVoiceState("idle");
    }
  }, []);

  useEffect(() => {
    const stopOnBlur = () => {
      if (pttHeldRef.current) {
        pttHeldRef.current = false;
        void stopPtt();
      }
    };
    window.addEventListener("blur", stopOnBlur);
    return () => {
      window.removeEventListener("blur", stopOnBlur);
      if (pttTimeoutRef.current !== null) {
        window.clearTimeout(pttTimeoutRef.current);
      }
      recorderRef.current?.dispose();
    };
  }, [stopPtt]);

  const handleFeedScroll = useCallback(() => {
    const feed = feedRef.current;
    if (!feed) return;
    stickToBottomRef.current = feed.scrollHeight - feed.scrollTop - feed.clientHeight < 48;
  }, []);

  useLayoutEffect(() => {
    const feed = feedRef.current;
    if (feed && stickToBottomRef.current) feed.scrollTop = feed.scrollHeight;
  }, [messages, cronBubbles]);

  const stopSpeech = () => {
    speechGenerationRef.current += 1;
    ttsPlayerRef.current?.stop();
  };

  const speakReply = async (text: string) => {
    const generation = speechGenerationRef.current + 1;
    speechGenerationRef.current = generation;
    try {
      const settings = await invoke<AudioSettings>("get_audio_settings");
      if (generation !== speechGenerationRef.current || !settings.ttsEnabled) return;
      const cleaned = cleanReplyForSpeech(text);
      if (!cleaned) return;
      let speech = cleaned;
      if (cleaned.length > SPEECH_DIRECT_LIMIT) {
        try {
          const condensed = await invoke<string>("condense_speech_text", {
            input: { text: cleaned.slice(0, 3000) },
          });
          if (generation !== speechGenerationRef.current) return;
          speech = condensed.trim() || `${cleaned.slice(0, 80)}。详细内容我放在聊天记录里了。`;
        } catch {
          if (generation !== speechGenerationRef.current) return;
          speech = `${cleaned.slice(0, 80)}。详细内容我放在聊天记录里了。`;
        }
      }
      await ttsPlayerRef.current?.speak(speech);
    } catch (error) {
      if (generation === speechGenerationRef.current) {
        setTtsError(describeFailure(error));
      }
    }
  };

  const selectConversation = async (conversationId: string | null) => {
    if (!nativeRuntime || isStreaming || selectionInFlightRef.current) return;

    selectionInFlightRef.current = true;
    stopSpeech();
    try {
      await hermesGateway.closeSession(hermesSessionKeyRef.current);
      hermesGateway.forgetSession(hermesSessionKeyRef.current);
      hermesSessionKeyRef.current = `chat-${createRequestId()}`;
      stickToBottomRef.current = true;
      setIsHistoryLoading(true);
      try {
        if (conversationId) {
          const persistentId = await hermesGateway.resumeSession(hermesSessionKeyRef.current, conversationId);
          const history = await hermesGateway.getHistory(hermesSessionKeyRef.current);
          setMessages(toChatMessages(history));
          setActiveConversationId(persistentId);
          void invoke("select_active_hermes_conversation", { conversationId: persistentId, isStreaming: false });
        } else {
          setMessages([]);
          setActiveConversationId(null);
        }
        setDraft("");
        setHistoryError(null);
        onAvatarCueChange("idle");
        void refreshConversations();
      } catch (error) {
        setHistoryError(describeFailure(error));
      } finally {
        setIsHistoryLoading(false);
      }
    } finally {
      selectionInFlightRef.current = false;
    }
  };

  useEffect(() => {
    activeConversationIdRef.current = activeConversationId;
  }, [activeConversationId]);

  // 只跟随 sharedConversationId 的外部变化（桌宠窗口选择、初始同步）。
  // 不能把 activeConversationId 列入依赖：本窗口自己切换会话时 active 同步生效，
  // 而 select_active 的回显事件异步到达，两者互相追逐会造成会话来回跳转。
  useEffect(() => {
    if (
      variant !== "detail" ||
      !sharedConversationId ||
      sharedConversationStreaming ||
      isStreaming ||
      sharedConversationId === activeConversationIdRef.current
    ) {
      return;
    }
    void selectConversation(sharedConversationId);
  }, [isStreaming, sharedConversationId, sharedConversationStreaming, variant]);

  useEffect(() => {
    if (variant !== "detail" || !activeConversationId || isStreaming || sharedConversationStreaming) return;
    let disposed = false;
    const refreshSharedHistory = () => {
      void hermesGateway.getHistory(hermesSessionKeyRef.current)
        .then((history) => {
          if (disposed) return;
          const next = toChatMessages(history);
          // 内容没变时保持原数组引用，避免 800ms 定时刷新触发整表重渲染。
          setMessages((current) =>
            current.length === next.length &&
            current.every((message, index) => {
              const incoming = next[index];
              return message.role === incoming.role && message.content === incoming.content;
            })
              ? current
              : next,
          );
        })
        .catch(() => {});
    };
    refreshSharedHistory();
    const timer = window.setInterval(refreshSharedHistory, 800);
    return () => {
      disposed = true;
      window.clearInterval(timer);
    };
  }, [activeConversationId, isStreaming, sharedConversationStreaming, variant]);

  const openDetailedChat = async () => {
    if (!nativeRuntime) return;
    try {
      await invoke("open_chat_window");
    } catch (error) {
      setHistoryError(describeFailure(error));
    }
  };

  const createDetailedChat = async () => {
    await selectConversation(null);
    await openDetailedChat();
  };

  const deleteConversation = async () => {
    if (!nativeRuntime || !conversationToDelete || isStreaming) return;

    setIsDeletingConversation(true);
    setDeleteConversationError(null);
    stopSpeech();
    try {
      if (conversationToDelete.id === activeConversationId) {
        await hermesGateway.closeSession(hermesSessionKeyRef.current);
        hermesGateway.forgetSession(hermesSessionKeyRef.current);
      }
      await hermesGateway.deleteSession(conversationToDelete.id);
      if (conversationToDelete.id === activeConversationId) {
        hermesSessionKeyRef.current = `chat-${createRequestId()}`;
        setMessages([]);
        setActiveConversationId(null);
      }
      setDraft("");
      setHistoryError(null);
      setConversationToDelete(null);
      onAvatarCueChange("idle");
      void refreshConversations();
    } catch (error) {
      setDeleteConversationError(describeFailure(error));
    } finally {
      setIsDeletingConversation(false);
    }
  };

  const send = async () => {
    const message = draft.trim();
    if (!message || isStreaming || isChatUnavailable) return;
    if (!nativeRuntime) {
      setMessages((current) => [
        ...current,
        {
          id: "error-" + Date.now(),
          role: "error",
          content: "浏览器预览不能连接模型服务。请在桌面程序中配置聊天路由后再聊天。",
        },
      ]);
      return;
    }

    stopSpeech();
    setTtsError(null);
    const requestId = createRequestId();
    const needsScreenObservation = requestsScreenObservation(message);
    setDraft("");
    activeReplyTextRef.current = "";
    speechMarkerHandledRef.current = null;
    toolActivityRef.current = null;
    activeRequestIdRef.current = requestId;
    setActiveRequestId(requestId);
    setLastProgressAt(Date.now());
    onAvatarCueChange("thinking");
    stickToBottomRef.current = true;
    setMessages((current) => [
      ...current,
      { id: "user-" + requestId, role: "user", content: message },
      {
        id: "assistant-" + requestId,
        role: "assistant",
        content: "",
        pendingLabel: needsScreenObservation ? "正在观察当前窗口…" : undefined,
      },
    ]);

    currentUserMessageRef.current = message;
    let activeHermesConversationId: string | null = null;
    try {
      let hermesPrompt = message;
      if (requestsMemoryContext(message)) {
        try {
          const memoryContextPack = await invoke<{ promptInjection: string }>("build_hermes_memory_context", {
            input: {
              hermesSessionId: hermesSessionKeyRef.current,
              userText: message,
            },
          });
          hermesPrompt = buildMemoryAwarePrompt(hermesPrompt, memoryContextPack);
        } catch {
          // 记忆上下文是增强能力，失败时不阻塞发送。
        }
      }
      if (needsScreenObservation) {
        screenObservationRequestRef.current = requestId;
        try {
          const screenSummary = await observeScreenForChat();
          if (activeRequestIdRef.current !== requestId) return;
          hermesPrompt = buildScreenAwarePrompt(hermesPrompt, screenSummary);
          setLastProgressAt(Date.now());
          setMessages((current) => current.map((item) =>
            item.id === "assistant-" + requestId
              ? { ...item, pendingLabel: "正在结合屏幕内容思考…" }
              : item,
          ));
        } finally {
          if (screenObservationRequestRef.current === requestId) {
            screenObservationRequestRef.current = null;
          }
        }
      }
      const persistentSessionId = await hermesGateway.submit(
        hermesSessionKeyRef.current,
        hermesPrompt,
        (persistentId, shortSessionId) => {
          activeHermesConversationId = persistentId;
          // 事件归属守卫用运行时短会话 ID：WS 事件的 sessionId 是短 ID（如 433dda15），
          // 而持久 ID（20260804_...）只用于会话列表/历史。两者不相等会导致
          // onPetReply 的迟到事件守卫永远拦截气泡，必须用短 ID 比对。
          activeRequestSessionIdRef.current = shortSessionId ?? null;
          setActiveConversationId(persistentId);
          void invoke("select_active_hermes_conversation", { conversationId: persistentId, isStreaming: true });
        },
      );
      if (activeRequestIdRef.current !== requestId) return;
      setActiveConversationId(persistentSessionId);
      void refreshConversations();
      setMessages((current) =>
        current.map((item) =>
          item.id === "assistant-" + requestId && !item.content
            ? { ...item, content: "这次没有收到可显示的回复。" }
            : item,
        ),
      );
      const reply = activeReplyTextRef.current.trim();
      if (reply) {
        const marker = splitSpeechMarker(reply);
        if (marker.speech) {
          if (speechMarkerHandledRef.current !== requestId) {
            speechMarkerHandledRef.current = requestId;
            void speakReply(marker.speech);
          }
        } else if (marker.body && speechMarkerHandledRef.current !== requestId) {
          // 与 complete 事件兜底播报共享同一守卫：未闭合标记短句场景下
          // complete 兜底已播过，这里再播会白做一次 TTS 合成。
          speechMarkerHandledRef.current = requestId;
          void speakReply(marker.body);
        }
      }
    } catch (error) {
      if (activeRequestIdRef.current !== requestId) return;
      showTransientAvatarCue("frustrated");
      const failureText = describeFailure(error);
      setMessages((current) =>
        current.map((item) =>
          item.id === "assistant-" + requestId
            ? { ...item, role: "error", content: failureText }
            : item,
        ),
      );
      if (variant === "quick" && onPetError) {
        // quick 无消息流：提交失败必须可见呈现，否则用户看到的是「一点反应都没有」。
        onPetError(failureText);
      }
    } finally {
      if (activeHermesConversationId) {
        void invoke("select_active_hermes_conversation", {
          conversationId: activeHermesConversationId,
          isStreaming: false,
        });
      }
      if (activeRequestIdRef.current === requestId) {
        activeRequestIdRef.current = null;
        setActiveRequestId(null);
        setLastProgressAt(null);
        setIsInterrupting(false);
        if (!activeReplyTextRef.current.trim()) onAvatarCueChange("idle");
      }
    }
  };

  const cancel = async () => {
    if (!activeRequestId || !nativeRuntime) return;
    const requestId = activeRequestId;
    setIsInterrupting(true);
    try {
      if (screenObservationRequestRef.current === requestId) {
        await stopPerceptionSession();
      }
      await hermesGateway.interrupt(hermesSessionKeyRef.current);
    } catch (error) {
      setMessages((current) => current.map((message) =>
        message.id === "assistant-" + requestId && !message.content
          ? { ...message, content: "停止请求未确认，已恢复输入；后台任务可能仍在运行。" }
          : message,
      ));
    } finally {
      hermesGateway.abandon(hermesSessionKeyRef.current);
      if (activeRequestIdRef.current === requestId) {
        activeRequestIdRef.current = null;
        setActiveRequestId(null);
        setLastProgressAt(null);
        onAvatarCueChange("idle");
        setMessages((current) => current.map((message) =>
          message.id === "assistant-" + requestId && !message.content
            ? { ...message, content: "已停止本轮处理。" }
            : message,
        ));
      }
      if (screenObservationRequestRef.current === requestId) {
        screenObservationRequestRef.current = null;
      }
      setIsInterrupting(false);
    }
  };

  const startPtt = async () => {
    if (!nativeRuntime || isStreaming || voiceState !== "idle") return;

    stopSpeech();
    setTtsError(null);
    setVoiceError(null);
    const recorder = recorderRef.current ?? new PttRecorder();
    recorderRef.current = recorder;
    try {
      const audioSettings = await invoke<AudioSettings>("get_audio_settings");
      if (!audioSettings.microphoneEnabled) {
        throw new Error("麦克风已在阿洛娜的房间中关闭。");
      }
      if (!pttHeldRef.current) return;
      await recorder.start(audioSettings.inputDeviceId);
      if (!pttHeldRef.current) {
        await stopPtt();
        return;
      }
      setVoiceState("recording");
      pttTimeoutRef.current = window.setTimeout(() => {
        pttHeldRef.current = false;
        void stopPtt();
      }, MAX_PTT_DURATION_MS);
    } catch (error) {
      setVoiceState("idle");
      setVoiceError(describeMicrophoneError(error));
    }
  };

  const beginPtt = (button: HTMLButtonElement | null, pointerId: number) => {
    if (voiceState !== "idle") return;
    pttHeldRef.current = true;
    if (button && pointerId >= 0) {
      button.setPointerCapture(pointerId);
    }
    void startPtt();
  };

  const endPtt = () => {
    if (!pttHeldRef.current) return;
    pttHeldRef.current = false;
    void stopPtt();
  };

  const submit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    void send();
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      void send();
    }
  };

  const activeConversation = conversations.find(
    (conversation) => conversation.id === activeConversationId,
  );

  const renderPttButton = (compact = false) => (
    <button
      className={[
        "chat-ptt",
        compact ? "chat-ptt--quick" : "",
        voiceState === "recording" ? "chat-ptt--recording" : "",
      ]
        .filter(Boolean)
        .join(" ")}
      type="button"
      title={compact ? (voiceState === "recording" ? "松开结束录音" : "按住说话") : undefined}
      aria-label={compact ? (voiceState === "recording" ? "松开结束录音" : "按住说话") : undefined}
      disabled={isChatUnavailable || isStreaming || voiceState === "transcribing"}
      aria-pressed={voiceState === "recording"}
      onPointerDown={(event) => beginPtt(event.currentTarget, event.pointerId)}
      onPointerUp={endPtt}
      onPointerCancel={endPtt}
      onLostPointerCapture={endPtt}
      onKeyDown={(event) => {
        if (!event.repeat && (event.key === " " || event.key === "Enter")) {
          event.preventDefault();
          beginPtt(null, -1);
        }
      }}
      onKeyUp={(event) => {
        if (event.key === " " || event.key === "Enter") {
          event.preventDefault();
          endPtt();
        }
      }}
    >
      {voiceState === "recording" ? (
        <Square size={12} fill="currentColor" aria-hidden="true" />
      ) : (
        <Mic size={14} aria-hidden="true" />
      )}
      {!compact && (
        <span>
          {voiceState === "recording" ? "松开" : voiceState === "transcribing" ? "转写中" : "按住说"}
        </span>
      )}
    </button>
  );

  const renderMessages = () => {
    if (isHistoryLoading) return <p className="chat-empty">正在打开对话…</p>;
    if (historyError) {
      return <p className="chat-empty">聊天记录暂时不可用：{historyError}</p>;
    }
    if (messages.length === 0 && cronBubbles.length === 0) {
      return <p className="chat-empty">开始新的对话。</p>;
    }
    return [...messages, ...cronBubbles].map((message) => {
      if (message.role === "approval" && message.approval) {
        return renderApprovalCard(message.approval, message.id);
      }
      if (message.role === "agent") {
        if (message.activity) {
          const { status, tools, eventCount, startedAt, completedAt } = message.activity;
          const operationCount = tools.reduce((total, tool) => total + tool.count, 0);
          const failedCount = tools.filter((tool) => tool.failed).length;
          const terminalOnly = tools.length > 0 && tools.every((tool) => tool.name === "本机命令");
          const singleToolName = tools.length === 1 ? tools[0].name : null;
          const title = terminalOnly
            ? status === "running"
              ? "正在运行终端命令"
              : status === "completed"
                ? (operationCount === 1 ? "已运行终端命令" : `已运行 ${operationCount} 条终端命令`)
                : (operationCount === 1 ? "终端命令未完成" : `${operationCount} 条终端命令中有 ${failedCount || 1} 条未完成`)
            : status === "running"
              ? (singleToolName ? `正在使用${singleToolName}` : `正在使用 ${operationCount} 个工具`)
              : status === "completed"
                ? (singleToolName ? `已使用${singleToolName}` : `已使用 ${operationCount} 个工具`)
                : (singleToolName ? `${singleToolName}未完成` : `${operationCount} 个工具中有 ${failedCount || 1} 个未完成`);
          const StatusIcon = status === "running" ? LoaderCircle : status === "completed" ? CircleCheck : CircleAlert;
          const elapsed = formatElapsed((completedAt ?? clock) - startedAt);
          return (
            <article key={message.id} className={`chat-agent-message chat-agent-message--${status}`} aria-label="Agent 工具活动">
              <header><StatusIcon size={14} aria-hidden="true" /><strong>{title}</strong><small>{elapsed}</small></header>
              <p>{status === "running" ? "阿洛娜正在处理，请稍候。" : status === "completed" ? "任务步骤已执行完毕。" : "部分步骤没有完成，可查看详情。"}</p>
              <details>
                <summary>查看操作详情（{eventCount} 条事件）</summary>
                <ul>{tools.map((tool, index) => <li key={`${tool.name}-${index}`}><span>{tool.name}{tool.failed ? "（未完成）" : ""}</span><small>{tool.count} 次</small></li>)}</ul>
              </details>
            </article>
          );
        }
        const lines = message.content
          .split("\n")
          .map((line) => line.trim())
          .filter(Boolean);
        const heading = lines[0] === "本次 Agent 活动" ? lines.shift() : "Agent 状态";
        return (
          <article key={message.id} className="chat-agent-message" aria-label="Agent 活动">
            <header><Sparkles size={14} aria-hidden="true" /><strong>{heading}</strong></header>
            {lines.length > 0 ? <ul>{lines.map((line, index) => <li key={`${message.id}-${index}`}>{line.replace(/^-\s*/, "")}</li>)}</ul> : <p>{message.content}</p>}
          </article>
        );
      }
      if (message.role === "cron") {
        return (
          <article key={message.id} className="chat-bubble chat-bubble--cron">
            <span className="chat-bubble__cron-tag">定时提醒</span>
            <MemoizedChatMarkdown content={message.content} />
          </article>
        );
      }
      return (
        <article
          key={message.id}
          className={[
            "chat-bubble",
            "chat-bubble--" + message.role,
            message.role === "assistant" && !message.content ? "chat-bubble--waiting" : "",
          ]
            .filter(Boolean)
            .join(" ")}
        >
          {message.role === "assistant" && message.content
            ? <MemoizedChatMarkdown content={message.content} />
            : message.content || message.pendingLabel || "正在组织语言…"}
          {message.diffs && message.diffs.length > 0 && (
            <LazyDiffDetails diffs={message.diffs} />
          )}
        </article>
      );
    });
  };

  const renderApprovalCard = (approval: AssistantToolApproval, key = approval.token) => (
    <article key={key} className="assistant-tool-approval" aria-label={`${approval.action}确认`}>
      <header><Sparkles size={14} aria-hidden="true" /><strong>需要确认</strong></header>
      <p>{approval.action}</p>
      <code title={approval.detail}>{approval.detail}</code>
      <footer>
        <button type="button" onClick={() => void respondToToolApproval(approval, false)}>拒绝</button>
        <button className="assistant-tool-approval__allow" type="button" onClick={() => void respondToToolApproval(approval, true)}>允许一次</button>
      </footer>
    </article>
  );

  const renderStallNotice = () => {
    if (!showStallNotice) return null;
    const seconds = Math.floor(silenceMs / 1_000);
    return (
      <aside className="chat-stall-notice" role="alert">
        <CircleAlert size={15} aria-hidden="true" />
        <p>已 {seconds} 秒没有新的进展，可能卡住了。你可以停止后重试。</p>
        <button type="button" disabled={isInterrupting} onClick={() => void cancel()}>{isInterrupting ? "停止中…" : "停止"}</button>
      </aside>
    );
  };

  const renderComposer = (compact = false) => (
    <form className={`chat-composer${compact ? " chat-composer--quick" : ""}`} onSubmit={submit}>
      <textarea
        value={draft}
        rows={compact ? 1 : 3}
        maxLength={16_000}
        placeholder={
          clickThrough
            ? "请先关闭鼠标穿透"
            : historyError
              ? "聊天记录不可用"
              : isHistoryLoading
                ? "正在打开对话…"
                : compact
                  ? "和阿洛娜说点什么…"
                  : "输入消息…"
        }
        disabled={isChatUnavailable || isStreaming || voiceState === "transcribing"}
        onChange={(event) => setDraft(event.target.value)}
        onKeyDown={handleKeyDown}
      />
      {compact ? (
        <>
          {renderPttButton(true)}
          {isStreaming ? (
            <button
              className="chat-send chat-send--cancel"
              type="button"
              title="停止生成"
              aria-label="停止生成"
              onClick={() => void cancel()}
            >
              <Square size={13} fill="currentColor" aria-hidden="true" />
            </button>
          ) : (
            <button
              className="chat-send chat-send--quick"
              type="submit"
              disabled={isChatUnavailable || voiceState !== "idle" || !draft.trim()}
              aria-label="发送消息"
            >
              <SendHorizontal size={16} aria-hidden="true" />
            </button>
          )}
        </>
      ) : isStreaming ? (
        <button
          className="chat-send chat-send--cancel"
          type="button"
          title="停止生成"
          aria-label="停止生成"
          onClick={() => void cancel()}
        >
          <Square size={13} fill="currentColor" aria-hidden="true" />
        </button>
      ) : (
        <div className="chat-actions">
          {renderPttButton()}
          <button
            className="chat-send"
            type="submit"
            disabled={isChatUnavailable || voiceState !== "idle" || !draft.trim()}
          >
            <SendHorizontal size={15} aria-hidden="true" />
            <span>发送</span>
          </button>
        </div>
      )}
    </form>
  );

  if (variant === "detail") {
    return (
      <>
        <main className="chat-workspace" aria-label="阿洛娜详细聊天">
          <aside className="chat-sidebar" aria-label="历史对话">
          <div className="chat-sidebar__heading">
            <div>
              <span className="eyebrow">对话</span>
              <h1>历史记录</h1>
            </div>
            <button
              className="chat-session-new"
              type="button"
              disabled={isStreaming}
              onClick={() => void selectConversation(null)}
            >
              <Plus size={15} aria-hidden="true" />
              <span>新建</span>
            </button>
          </div>
          <p className="chat-sidebar__hint">对话保存在本机；长期记忆可跨对话使用。</p>
          <div className="chat-session-list">
            {conversations.length === 0 ? (
              <p className="chat-session-empty">还没有已保存的对话。</p>
            ) : (
              conversations.map((conversation) => (
                <div className="chat-session-row" key={conversation.id}>
                  <button
                    className={"chat-session" + (conversation.id === activeConversationId ? " chat-session--active" : "")}
                    type="button"
                    disabled={isStreaming}
                    onClick={() => void selectConversation(conversation.id)}
                  >
                    <span>{conversationTitle(conversation)}</span>
                    <small>{conversationTime(conversation.startedAt)}</small>
                  </button>
                  <button
                    className="chat-session-delete"
                    type="button"
                    title={`删除“${conversationTitle(conversation)}”`}
                    aria-label={`删除“${conversationTitle(conversation)}”`}
                    disabled={isStreaming}
                    onClick={() => {
                      setDeleteConversationError(null);
                      setConversationToDelete(conversation);
                    }}
                  >
                    <Trash2 size={14} aria-hidden="true" />
                  </button>
                </div>
              ))
            )}
          </div>
          </aside>

          <section className="chat-detail">
          <header className="chat-detail__header">
            <div>
              <span className="eyebrow">当前对话</span>
              <h2>{activeConversation ? conversationTitle(activeConversation) : "新对话"}</h2>
            </div>
            {ttsState !== "idle" && (
              <button
                className="chat-tts-stop"
                type="button"
                onClick={() => {
                  stopSpeech();
                  setTtsError(null);
                }}
              >
                <VolumeX size={14} aria-hidden="true" />
                <span>停止朗读</span>
              </button>
            )}
            <button
              type="button"
              className="chat-agent-settings"
              onClick={() => setAgentSettingsOpen(true)}
            >
              <Settings2 size={15} aria-hidden="true" />
              <span>Agent 设置</span>
            </button>
           </header>
           {connectionIssue && <p className="chat-connection-issue" role="alert">{connectionIssue}</p>}
           <div ref={feedRef} className="chat-feed chat-feed--detail" aria-live="polite" aria-label="聊天记录" onScroll={handleFeedScroll}>
             {renderMessages()}
             {renderStallNotice()}
           </div>
           <div className="chat-detail__composer-area">
             {renderComposer()}
             <div className="chat-detail__composer-meta">
               <p className="chat-hint">本机语音转写 · Enter 发送</p>
               {voiceError && <p className="chat-voice-error" role="alert">{voiceError}</p>}
               {ttsError && <p className="chat-voice-error" role="alert">回复播报失败：{ttsError}</p>}
             </div>
           </div>
          </section>
        </main>
        {conversationToDelete && (
          <div className="chat-delete-backdrop" role="presentation">
            <section
              className="chat-delete-dialog"
              role="alertdialog"
              aria-modal="true"
              aria-labelledby="chat-delete-title"
              aria-describedby="chat-delete-description"
            >
              <div className="chat-delete-dialog__icon" aria-hidden="true">
                <Trash2 size={18} />
              </div>
              <p className="chat-delete-dialog__eyebrow">删除对话</p>
              <h2 id="chat-delete-title">删除这段对话？</h2>
              <p id="chat-delete-description">
                “{conversationTitle(conversationToDelete)}”及其中的消息会从本机永久删除。
                长期记忆不受影响，可在“设置 → 长期记忆”中管理。
              </p>
              {deleteConversationError && (
                <p className="chat-delete-dialog__error" role="alert">
                  {deleteConversationError}
                </p>
              )}
              <div className="chat-delete-dialog__actions">
                <button
                  type="button"
                  disabled={isDeletingConversation}
                  onClick={() => {
                    setConversationToDelete(null);
                    setDeleteConversationError(null);
                  }}
                >
                  取消
                </button>
                <button
                  className="chat-delete-dialog__confirm"
                  type="button"
                  disabled={isDeletingConversation}
                  onClick={() => void deleteConversation()}
                >
                  {isDeletingConversation ? "正在删除…" : "永久删除"}
                </button>
              </div>
            </section>
          </div>
        )}
        <AgentSettingsDialog open={agentSettingsOpen} onClose={() => setAgentSettingsOpen(false)} />
      </>
    );
  }

  return (
    <>
      {quickApproval && (
        <div className="assistant-tool-approval-popover">
          {renderApprovalCard(quickApproval, `quick-${quickApproval.token}`)}
        </div>
      )}
      <div className="quick-actions" aria-label="聊天操作">
        <button className="chat-toggle" type="button" onClick={() => void openDetailedChat()}>
          <MessageCircle size={15} aria-hidden="true" />
          <span>聊天</span>
        </button>
        <button
          className="chat-toggle chat-toggle--new"
          type="button"
          disabled={isStreaming || clickThrough}
          onClick={() => void createDetailedChat()}
        >
          <Plus size={15} aria-hidden="true" />
          <span>新建</span>
        </button>
      </div>
      <section className="companion-panel companion-panel--quick" aria-label="阿洛娜快捷输入">
        {connectionIssue && <p className="chat-connection-issue chat-connection-issue--quick" role="alert">{connectionIssue}</p>}
        {renderComposer(true)}
      </section>
      {approvalError && <p className="assistant-tool-approval-error" role="alert">{approvalError}</p>}
    </>
  );
}
