import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  MessageCircle,
  Mic,
  Plus,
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
import { AgentSettingsDialog } from "./AgentSettingsDialog";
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
type ChatMessage = {
  id: string;
  role: "user" | "assistant" | "agent" | "approval" | "error";
  content: string;
  approval?: AssistantToolApproval;
};
type ChatPanelProps = {
  variant?: "quick" | "detail";
  clickThrough?: boolean;
  onAvatarCueChange: (cue: AvatarCue) => void;
  onSpeechLevelChange: (level: number | null) => void;
};

const createRequestId = () =>
  typeof crypto.randomUUID === "function"
    ? crypto.randomUUID()
    : "chat-" + Date.now() + "-" + Math.random().toString(36).slice(2);

function describeFailure(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  return message || "这次没有顺利收到回复，请检查网络或模型设置后再试。";
}

function asConversation(record: HermesSessionSummary): ConversationRecord {
  return {
    id: record.id,
    title: record.title,
    preview: record.preview,
    startedAt: record.started_at,
    messageCount: record.message_count,
  };
}

function toChatMessages(history: HermesHistoryMessage[]): ChatMessage[] {
  return history.flatMap((message, index) => {
    const content = String(message.text ?? "").trim();
    if (!content) return [];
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

export function ChatPanel({
  variant = "quick",
  clickThrough = false,
  onAvatarCueChange,
  onSpeechLevelChange,
}: ChatPanelProps) {
  const [draft, setDraft] = useState("");
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [conversations, setConversations] = useState<ConversationRecord[]>([]);
  const [activeConversationId, setActiveConversationId] = useState<string | null>(null);
  const [activeRequestId, setActiveRequestId] = useState<string | null>(null);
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
  const feedRef = useRef<HTMLDivElement>(null);
  const activeRequestIdRef = useRef<string | null>(null);
  const activeReplyTextRef = useRef("");
  const hermesSessionKeyRef = useRef(`chat-${createRequestId()}`);
  const recorderRef = useRef<PttRecorder | null>(null);
  const ttsPlayerRef = useRef<TtsPlayer | null>(null);
  const speechGenerationRef = useRef(0);
  const pttHeldRef = useRef(false);
  const pttTimeoutRef = useRef<number | null>(null);
  const nativeRuntime = isTauri();
  const isStreaming = activeRequestId !== null;
  const isChatUnavailable = clickThrough || isHistoryLoading || historyError !== null;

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
    if (!nativeRuntime) return;

    return hermesGateway.onEvent((event) => {
      if (activeRequestIdRef.current === null) return;
      const requestId = activeRequestIdRef.current;
      if (event.type === "message.delta") {
        const content = String(event.payload.delta ?? event.payload.content ?? event.payload.text ?? "");
        if (!content) return;
        activeReplyTextRef.current += content;
        onAvatarCueChange("speaking");
        setMessages((current) => current.map((message) =>
          message.id === "assistant-" + requestId ? { ...message, content: message.content + content } : message,
        ));
        return;
      }
      if (event.type === "message.complete") {
        // Hermes may intentionally suppress token deltas for short answers and
        // deliver the entire reply in the terminal event.
        const content = String(event.payload.text ?? event.payload.content ?? event.payload.message ?? "");
        if (!content || activeReplyTextRef.current) return;
        activeReplyTextRef.current = content;
        onAvatarCueChange("speaking");
        setMessages((current) => current.map((message) =>
          message.id === "assistant-" + requestId ? { ...message, content } : message,
        ));
        return;
      }
      if (event.type.startsWith("tool.")) {
        const detail = String(event.payload.label ?? event.payload.message ?? event.payload.name ?? "正在执行工具");
        setMessages((current) => [...current, {
          id: `tool-${Date.now()}-${Math.random().toString(36).slice(2)}`,
          role: "agent",
          content: detail,
        }]);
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
      }
    });
  }, [nativeRuntime, onAvatarCueChange]);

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

  useLayoutEffect(() => {
    const feed = feedRef.current;
    if (feed) feed.scrollTop = feed.scrollHeight;
  }, [messages]);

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
      await ttsPlayerRef.current?.speak(text);
    } catch (error) {
      if (generation === speechGenerationRef.current) {
        setTtsError(describeFailure(error));
      }
    }
  };

  const selectConversation = async (conversationId: string | null) => {
    if (!nativeRuntime || isStreaming) return;

    stopSpeech();
    await hermesGateway.closeSession(hermesSessionKeyRef.current);
    hermesGateway.forgetSession(hermesSessionKeyRef.current);
    hermesSessionKeyRef.current = `chat-${createRequestId()}`;
    setIsHistoryLoading(true);
    try {
      if (conversationId) {
        const persistentId = await hermesGateway.resumeSession(hermesSessionKeyRef.current, conversationId);
        const history = await hermesGateway.getHistory(hermesSessionKeyRef.current);
        setMessages(toChatMessages(history));
        setActiveConversationId(persistentId);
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
  };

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
    setDraft("");
    activeReplyTextRef.current = "";
    activeRequestIdRef.current = requestId;
    setActiveRequestId(requestId);
    onAvatarCueChange("thinking");
    setMessages((current) => [
      ...current,
      { id: "user-" + requestId, role: "user", content: message },
      { id: "assistant-" + requestId, role: "assistant", content: "" },
    ]);

    try {
      const persistentSessionId = await hermesGateway.submit(hermesSessionKeyRef.current, message);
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
        void speakReply(reply);
      }
    } catch (error) {
      setMessages((current) =>
        current.map((item) =>
          item.id === "assistant-" + requestId
            ? { ...item, role: "error", content: describeFailure(error) }
            : item,
        ),
      );
    } finally {
      if (activeRequestIdRef.current === requestId) {
        activeRequestIdRef.current = null;
        setActiveRequestId(null);
        onAvatarCueChange("idle");
      }
    }
  };

  const cancel = async () => {
    if (!activeRequestId || !nativeRuntime) return;
    try {
      await hermesGateway.interrupt(hermesSessionKeyRef.current);
    } catch (error) {
      setMessages((current) => [
        ...current,
        { id: "error-" + Date.now(), role: "error", content: describeFailure(error) },
      ]);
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
    if (messages.length === 0) {
      return <p className="chat-empty">开始新的对话。</p>;
    }
    return messages.map((message) => {
      if (message.role === "approval" && message.approval) {
        return renderApprovalCard(message.approval, message.id);
      }
      if (message.role === "agent") {
        const lines = message.content
          .split("\n")
          .map((line) => line.trim())
          .filter(Boolean);
        const heading = lines[0] === "本次 Agent 活动" ? lines.shift() : "正在处理";
        return (
          <article key={message.id} className="chat-agent-message" aria-label="Agent 活动">
            <header><Sparkles size={14} aria-hidden="true" /><strong>{heading}</strong></header>
            {lines.length > 0 ? <ul>{lines.map((line, index) => <li key={`${message.id}-${index}`}>{line.replace(/^-\s*/, "")}</li>)}</ul> : <p>{message.content}</p>}
          </article>
        );
      }
      return (
        <p
          key={message.id}
          className={[
            "chat-bubble",
            "chat-bubble--" + message.role,
            message.role === "assistant" && !message.content ? "chat-bubble--waiting" : "",
          ]
            .filter(Boolean)
            .join(" ")}
        >
          {message.content || "正在组织语言…"}
        </p>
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
           <div ref={feedRef} className="chat-feed chat-feed--detail" aria-live="polite" aria-label="聊天记录">
             {renderMessages()}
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
        {renderComposer(true)}
      </section>
      {approvalError && <p className="assistant-tool-approval-error" role="alert">{approvalError}</p>}
    </>
  );
}
