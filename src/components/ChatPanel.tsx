import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  FolderOpen,
  MessageCircle,
  Mic,
  Plus,
  SendHorizontal,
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
import type { AvatarCue } from "./Live2DCanvas";

type ChatStreamDelta = { requestId: string; content: string };
type ChatStreamCompletion = { persistenceWarning?: string };
type PttTranscription = { content: string };
type StoredChatMessage = {
  id: string;
  role: "user" | "assistant" | "system";
  content: string;
  status: string;
  kind: "chat" | "agent_activity" | "agent_reply";
};
type ConversationRecord = {
  id: string;
  title: string | null;
  createdAt: string;
  updatedAt: string;
};
type RecentChat = {
  conversation: ConversationRecord | null;
  messages: StoredChatMessage[];
};
type ChatMessage = {
  id: string;
  role: "user" | "assistant" | "agent" | "error";
  content: string;
};
type AgentActivity = { label: string; detail: string };
type AgentPatch = {
  approvalToken: string;
  relativePath: string;
  expectedContent: string;
  replacement: string;
};
type AgentTest = { approvalToken: string; id: string; label: string; timeoutSeconds: number };
type ChatAgentState = {
  agent: {
    taskId: string;
    goal: string;
    workspace: string;
    status: "planning" | "running" | "awaiting_patch_approval" | "awaiting_test_approval" | "completed" | "failed" | "cancelled";
    plan: string[];
    summary: string;
    stepsCompleted: number;
    executionMode: "review" | "workspace_write";
    activities: AgentActivity[];
    historySaved: boolean;
  };
  codeTask: {
    status: "active" | "cancelled";
    pendingPatch: AgentPatch | null;
    pendingTest: AgentTest | null;
  };
};

const AGENT_WORKSPACE_STORAGE_KEY = "you-ai.agent-workspace";

function loadRememberedAgentWorkspace(): string {
  try {
    return window.localStorage.getItem(AGENT_WORKSPACE_STORAGE_KEY) ?? "";
  } catch {
    return "";
  }
}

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

function toChatMessages(storedMessages: StoredChatMessage[]): ChatMessage[] {
  return storedMessages
    .filter(
      (message) =>
        message.status === "completed" &&
        (message.role === "user" || message.role === "assistant" || message.kind === "agent_activity"),
    )
    .map((message) => ({
      id: message.id,
      role: message.kind === "agent_activity"
        ? "agent"
        : message.role === "user"
          ? "user"
          : "assistant",
      content: message.content,
    }));
}

function conversationTitle(conversation: ConversationRecord): string {
  return conversation.title?.trim() || "未命名对话";
}

function conversationTime(isoTime: string): string {
  return isoTime.length >= 16 ? isoTime.slice(5, 16).replace("T", " ") : "";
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
  const [agentMode, setAgentMode] = useState(false);
  const [agentWorkspace, setAgentWorkspace] = useState(loadRememberedAgentWorkspace);
  const [isSelectingAgentWorkspace, setIsSelectingAgentWorkspace] = useState(false);
  const [agentState, setAgentState] = useState<ChatAgentState | null>(null);
  const [agentBusy, setAgentBusy] = useState(false);
  const [agentError, setAgentError] = useState<string | null>(null);
  const feedRef = useRef<HTMLDivElement>(null);
  const activeRequestIdRef = useRef<string | null>(null);
  const activeReplyTextRef = useRef("");
  const recorderRef = useRef<PttRecorder | null>(null);
  const ttsPlayerRef = useRef<TtsPlayer | null>(null);
  const speechGenerationRef = useRef(0);
  const pttHeldRef = useRef(false);
  const pttTimeoutRef = useRef<number | null>(null);
  const nativeRuntime = isTauri();
  const isStreaming = activeRequestId !== null;
  const isAgentRunning = agentBusy || agentState?.agent.status === "planning" || agentState?.agent.status === "running";
  const isAgentAwaitingApproval = agentState?.agent.status === "awaiting_patch_approval" || agentState?.agent.status === "awaiting_test_approval";
  const isChatUnavailable = clickThrough || isHistoryLoading || historyError !== null;

  const loadSelectedChat = useCallback(async () => {
    if (!nativeRuntime) {
      setMessages([]);
      setActiveConversationId(null);
      setHistoryError(null);
      setIsHistoryLoading(false);
      return;
    }

    setIsHistoryLoading(true);
    try {
      const history = await invoke<RecentChat>("load_selected_chat");
      setMessages(toChatMessages(history.messages));
      setActiveConversationId(history.conversation?.id ?? null);
      setHistoryError(null);
    } catch (error) {
      setHistoryError(describeFailure(error));
    } finally {
      setIsHistoryLoading(false);
    }
  }, [nativeRuntime]);

  const refreshConversations = useCallback(async () => {
    if (!nativeRuntime) {
      setConversations([]);
      return;
    }
    try {
      setConversations(await invoke<ConversationRecord[]>("list_chat_conversations"));
    } catch {
      setConversations([]);
    }
  }, [nativeRuntime]);

  useEffect(() => {
    let disposed = false;
    let stopListening: (() => void) | undefined;
    void loadSelectedChat();
    void refreshConversations();

    if (nativeRuntime) {
      void listen("conversation-changed", () => {
        if (!disposed) {
          void loadSelectedChat();
          void refreshConversations();
        }
      }).then((unlisten) => {
        if (disposed) {
          unlisten();
        } else {
          stopListening = unlisten;
        }
      });
    }

    return () => {
      disposed = true;
      stopListening?.();
    };
  }, [loadSelectedChat, nativeRuntime, refreshConversations]);

  useEffect(() => {
    if (!nativeRuntime) return;
    void invoke<ChatAgentState | null>("get_chat_agent")
      .then((state) => setAgentState(state))
      .catch(() => setAgentState(null));
  }, [nativeRuntime]);

  useEffect(() => {
    const workspace = agentWorkspace.trim();
    if (!workspace) return;
    try {
      window.localStorage.setItem(AGENT_WORKSPACE_STORAGE_KEY, workspace);
    } catch {
      // 工作区路径只是本机便利设置；浏览器存储不可用时不影响 Agent。
    }
  }, [agentWorkspace]);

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

    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen<ChatStreamDelta>("chat-stream-delta", ({ payload }) => {
      if (payload.requestId !== activeRequestIdRef.current) return;
      activeReplyTextRef.current += payload.content;
      onAvatarCueChange("speaking");
      setMessages((current) =>
        current.map((message) =>
          message.id === "assistant-" + payload.requestId
            ? { ...message, content: message.content + payload.content }
            : message,
        ),
      );
    }).then((stopListening) => {
      if (disposed) {
        stopListening();
      } else {
        unlisten = stopListening;
      }
    });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [nativeRuntime, onAvatarCueChange]);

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
    if (!nativeRuntime || isStreaming || isAgentRunning || isAgentAwaitingApproval) return;

    stopSpeech();
    try {
      const history = await invoke<RecentChat>("select_chat_conversation", {
        input: { conversationId },
      });
      setMessages(toChatMessages(history.messages));
      setActiveConversationId(history.conversation?.id ?? null);
      setDraft("");
      setHistoryError(null);
      onAvatarCueChange("idle");
      void refreshConversations();
    } catch (error) {
      setHistoryError(describeFailure(error));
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
    if (!nativeRuntime || !conversationToDelete || isStreaming || isAgentRunning || isAgentAwaitingApproval) return;

    setIsDeletingConversation(true);
    setDeleteConversationError(null);
    stopSpeech();
    try {
      const history = await invoke<RecentChat>("delete_chat_conversation", {
        input: { conversationId: conversationToDelete.id },
      });
      setMessages(toChatMessages(history.messages));
      setActiveConversationId(history.conversation?.id ?? null);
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

  const persistCompletedAgentTurn = async (state: ChatAgentState) => {
    if (state.agent.status !== "completed" || state.agent.historySaved) return false;
    const history = await invoke<RecentChat>("persist_chat_agent_turn", {
      input: { taskId: state.agent.taskId },
    });
    setMessages(toChatMessages(history.messages));
    setActiveConversationId(history.conversation?.id ?? null);
    setAgentState(null);
    void refreshConversations();
    return true;
  };

  const startAgent = async () => {
    const goal = draft.trim();
    if (!goal || !nativeRuntime || isStreaming || agentBusy) return;
    if (!agentWorkspace.trim()) {
      setAgentError("请先选择工作区。");
      return;
    }

    const requestId = createRequestId();
    setAgentBusy(true);
    setAgentError(null);
    stopSpeech();
    setDraft("");
    onAvatarCueChange("thinking");
    setMessages((current) => [
      ...current,
      { id: "user-agent-" + requestId, role: "user", content: goal },
      { id: "agent-pending-" + requestId, role: "agent", content: "正在处理任务…" },
    ]);
    try {
      const state = await invoke<ChatAgentState>("start_chat_agent", {
        input: {
          goal,
          workspace: agentWorkspace.replace(/\\/g, "/"),
          executionMode: "workspace_write",
        },
      });
      setAgentState(state);
      if (await persistCompletedAgentTurn(state)) {
        void speakReply(state.agent.summary);
      }
      setAgentMode(false);
    } catch (error) {
      setMessages((current) =>
        current.map((message) =>
          message.id === "agent-pending-" + requestId
            ? { ...message, role: "error", content: describeFailure(error) }
            : message,
        ),
      );
      setAgentError(describeFailure(error));
    } finally {
      setAgentBusy(false);
      onAvatarCueChange("idle");
    }
  };

  const selectAgentWorkspace = async () => {
    if (!nativeRuntime || isSelectingAgentWorkspace || isAgentRunning || isAgentAwaitingApproval) return;

    setIsSelectingAgentWorkspace(true);
    setAgentError(null);
    try {
      const selected = await invoke<string | null>("select_agent_workspace_folder");
      if (typeof selected === "string") {
        setAgentWorkspace(selected.replace(/\\/g, "/"));
      }
    } catch (error) {
      setAgentError("无法打开文件夹选择器：" + describeFailure(error));
    } finally {
      setIsSelectingAgentWorkspace(false);
    }
  };

  const confirmAgentPatch = async () => {
    const patch = agentState?.codeTask.pendingPatch;
    if (!agentState || !patch || agentBusy) return;
    setAgentBusy(true);
    setAgentError(null);
    try {
      const state = await invoke<ChatAgentState>("confirm_chat_agent_patch", {
        input: { taskId: agentState.agent.taskId, approvalToken: patch.approvalToken },
      });
      setAgentState(state);
      if (await persistCompletedAgentTurn(state)) {
        void speakReply(state.agent.summary);
      }
    } catch (error) {
      setAgentError(describeFailure(error));
    } finally {
      setAgentBusy(false);
    }
  };

  const confirmAgentTest = async () => {
    const test = agentState?.codeTask.pendingTest;
    if (!agentState || !test || agentBusy) return;
    setAgentBusy(true);
    setAgentError(null);
    try {
      const state = await invoke<ChatAgentState>("confirm_chat_agent_test", {
        input: { taskId: agentState.agent.taskId, approvalToken: test.approvalToken },
      });
      setAgentState(state);
      if (await persistCompletedAgentTurn(state)) {
        void speakReply(state.agent.summary);
      }
    } catch (error) {
      setAgentError(describeFailure(error));
    } finally {
      setAgentBusy(false);
    }
  };

  const cancelAgent = async () => {
    if (!agentState || agentBusy) return;
    setAgentBusy(true);
    setAgentError(null);
    try {
      setAgentState(await invoke<ChatAgentState>("cancel_chat_agent", { taskId: agentState.agent.taskId }));
    } catch (error) {
      setAgentError(describeFailure(error));
    } finally {
      setAgentBusy(false);
    }
  };

  const send = async () => {
    const message = draft.trim();
    if (!message || isStreaming || isChatUnavailable || isAgentRunning || isAgentAwaitingApproval) return;
    if (agentMode) {
      await startAgent();
      return;
    }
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
      const completion = await invoke<ChatStreamCompletion>("start_chat_stream", {
        input: { requestId, message },
      });
      setMessages((current) =>
        current.map((item) =>
          item.id === "assistant-" + requestId && !item.content
            ? { ...item, content: "这次没有收到可显示的回复。" }
            : item,
        ),
      );
      const persistenceWarning = completion.persistenceWarning;
      if (persistenceWarning) {
        setMessages((current) => [
          ...current,
          {
            id: "persistence-" + requestId,
            role: "error",
            content: persistenceWarning,
          },
        ]);
      }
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
      await invoke("cancel_chat_stream", { requestId: activeRequestId });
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
      if (message.role === "agent") {
        const lines = message.content
          .split("\n")
          .map((line) => line.trim())
          .filter(Boolean);
        const heading = lines[0] === "本次 Agent 活动" ? lines.shift() : "任务执行中";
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

  const renderAgentCard = () => {
    if (!agentState || agentState.agent.historySaved) return null;
    const patch = agentState.codeTask.pendingPatch;
    const test = agentState.codeTask.pendingTest;
    const status = agentState.agent.status;
    return (
      <section className="chat-agent-card" aria-label="Agent 执行过程">
        <header>
          <div>
            <span>任务执行</span>
            <strong>{agentState.agent.goal}</strong>
            <small>{agentState.agent.workspace}</small>
          </div>
          {!["completed", "failed", "cancelled"].includes(status) && (
            <button type="button" disabled={agentBusy} onClick={() => void cancelAgent()}>停止</button>
          )}
        </header>
        {agentState.agent.plan.length > 0 && (
          <ol>
            {agentState.agent.plan.map((step, index) => <li key={`${index}-${step}`}>{step}</li>)}
          </ol>
        )}
        {agentState.agent.activities.length > 0 && (
          <ul className="chat-agent-card__activity">
            {agentState.agent.activities.map((activity, index) => <li key={`${index}-${activity.label}`}><strong>{activity.label}</strong><span>{activity.detail}</span></li>)}
          </ul>
        )}
        <p className={`chat-agent-card__summary chat-agent-card__summary--${status}`}>{agentBusy || isAgentRunning ? "正在处理当前工作区…" : agentState.agent.summary}</p>
        <p className="chat-agent-card__meta">已完成 {agentState.agent.stepsCompleted} 个受限步骤；只会在当前工作区内操作。</p>
        {patch && (
          <div className="chat-agent-approval">
            <strong>等待写入确认 · {patch.relativePath}</strong>
            <p>说明：{agentState.agent.summary}</p>
            <div className="chat-agent-diff"><pre>{patch.expectedContent}</pre><pre>{patch.replacement}</pre></div>
            <button type="button" disabled={agentBusy} onClick={() => void confirmAgentPatch()}>确认写入补丁</button>
          </div>
        )}
        {test && (
          <div className="chat-agent-approval">
            <strong>等待测试确认 · {test.label}</strong>
            <p>测试上限 {test.timeoutSeconds} 秒，只会运行仓库声明的测试。</p>
            <button type="button" disabled={agentBusy} onClick={() => void confirmAgentTest()}>确认运行测试</button>
          </div>
        )}
        {agentError && <p className="chat-agent-card__error" role="alert">{agentError}</p>}
      </section>
    );
  };

  const renderComposer = (compact = false) => (
    <form className={`chat-composer${compact ? " chat-composer--quick" : ""}`} onSubmit={submit}>
      {!compact && agentMode && (
        <div className="chat-agent-context" role="status">
          <div className="chat-agent-context__header"><Sparkles size={15} aria-hidden="true" /><strong>任务模式</strong><span>操作步骤会显示在对话中。</span></div>
          <div className="chat-agent-context__workspace"><span>当前工作区</span><code title={agentWorkspace}>{agentWorkspace || "尚未设置"}</code><button type="button" disabled={!nativeRuntime || isSelectingAgentWorkspace || isAgentRunning || isAgentAwaitingApproval} onClick={() => void selectAgentWorkspace()}><FolderOpen size={14} aria-hidden="true" />{isSelectingAgentWorkspace ? "正在打开…" : agentWorkspace ? "更换文件夹" : "选择文件夹"}</button></div>
          <p>读取、修改和测试仅限当前工作区。工作区外路径、网络、Shell 和 Git 不可用。</p>
        </div>
      )}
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
                  : agentMode
                    ? "描述任务…"
                    : "输入消息…"
        }
        disabled={isChatUnavailable || isStreaming || isAgentRunning || isAgentAwaitingApproval || voiceState === "transcribing"}
        onChange={(event) => setDraft(event.target.value)}
        onKeyDown={handleKeyDown}
      />
      {compact ? (
        <>
          <button className="chat-agent-toggle" type="button" title="在详细聊天中使用 Agent" aria-label="在详细聊天中使用 Agent" disabled={isChatUnavailable || isStreaming || isAgentRunning || isAgentAwaitingApproval} onClick={() => void openDetailedChat()}><Sparkles size={14} aria-hidden="true" /></button>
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
          <button
            className={`chat-agent-toggle${agentMode ? " chat-agent-toggle--active" : ""}`}
            type="button"
            disabled={isChatUnavailable || isStreaming || isAgentRunning || isAgentAwaitingApproval}
            onClick={() => {
              setAgentMode((current) => !current);
              setAgentError(null);
            }}
          >
            <Sparkles size={15} aria-hidden="true" />
            <span>{agentMode ? "任务模式" : "任务"}</span>
          </button>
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
              disabled={isStreaming || isAgentRunning || isAgentAwaitingApproval}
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
                    disabled={isStreaming || isAgentRunning || isAgentAwaitingApproval}
                    onClick={() => void selectConversation(conversation.id)}
                  >
                    <span>{conversationTitle(conversation)}</span>
                    <small>{conversationTime(conversation.updatedAt)}</small>
                  </button>
                  <button
                    className="chat-session-delete"
                    type="button"
                    title={`删除“${conversationTitle(conversation)}”`}
                    aria-label={`删除“${conversationTitle(conversation)}”`}
                    disabled={isStreaming || isAgentRunning || isAgentAwaitingApproval}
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
          </header>
           <div ref={feedRef} className="chat-feed chat-feed--detail" aria-live="polite" aria-label="聊天记录">
             {renderMessages()}
           </div>
           {renderAgentCard()}
           {renderComposer()}
           <p className="chat-hint">本机语音转写 · Enter 发送 · 任务仅在当前工作区内运行</p>
          {voiceError && <p className="chat-voice-error" role="alert">{voiceError}</p>}
          {ttsError && <p className="chat-voice-error" role="alert">回复播报失败：{ttsError}</p>}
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
      </>
    );
  }

  return (
    <>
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
    </>
  );
}
