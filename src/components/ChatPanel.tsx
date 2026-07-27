import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { MessageCircle, Mic, SendHorizontal, Square, VolumeX, X } from "lucide-react";
import {
  type FormEvent,
  type KeyboardEvent,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import type { AvatarCue } from "./Live2DCanvas";
import { MAX_PTT_DURATION_MS, PttRecorder } from "../audio/pttRecorder";
import { type AudioSettings, describeMicrophoneError } from "../audio/audioSettings";
import { TtsPlayer, type TtsPlaybackState } from "../audio/ttsPlayer";

type ChatStreamDelta = {
  requestId: string;
  content: string;
};

type ChatStreamCompletion = {
  persistenceWarning?: string;
};

type PttTranscription = {
  content: string;
};

type StoredChatMessage = {
  id: string;
  role: "user" | "assistant" | "system";
  content: string;
  status: string;
};

type RecentChat = {
  messages: StoredChatMessage[];
};

type ChatMessage = {
  id: string;
  role: "user" | "assistant" | "error";
  content: string;
};

type ChatPanelProps = {
  coreVersion: string;
  clickThrough: boolean;
  live2dMessage: string;
  live2dStatusLabel: string;
  onAvatarCueChange: (cue: AvatarCue) => void;
  onSpeechLevelChange: (level: number | null) => void;
};

const createRequestId = () =>
  typeof crypto.randomUUID === "function"
    ? crypto.randomUUID()
    : `chat-${Date.now()}-${Math.random().toString(36).slice(2)}`;

function describeFailure(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  return message || "这次没有顺利收到回复，请检查网络或模型设置后再试。";
}

export function ChatPanel({
  coreVersion,
  clickThrough,
  live2dMessage,
  live2dStatusLabel,
  onAvatarCueChange,
  onSpeechLevelChange,
}: ChatPanelProps) {
  const [isOpen, setIsOpen] = useState(false);
  const [draft, setDraft] = useState("");
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [activeRequestId, setActiveRequestId] = useState<string | null>(null);
  const [isHistoryLoading, setIsHistoryLoading] = useState(true);
  const [historyError, setHistoryError] = useState<string | null>(null);
  const [voiceState, setVoiceState] = useState<"idle" | "recording" | "transcribing">("idle");
  const [voiceError, setVoiceError] = useState<string | null>(null);
  const [ttsState, setTtsState] = useState<TtsPlaybackState>("idle");
  const [ttsError, setTtsError] = useState<string | null>(null);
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
  const isChatUnavailable = clickThrough || isHistoryLoading || historyError !== null;

  useEffect(() => {
    if (!nativeRuntime) {
      setIsHistoryLoading(false);
      return;
    }

    let disposed = false;
    invoke<RecentChat>("load_recent_chat")
      .then(({ messages: storedMessages }) => {
        if (disposed) {
          return;
        }
        setMessages(
          storedMessages
            .filter(
              (message) =>
                message.status === "completed" &&
                (message.role === "user" || message.role === "assistant"),
            )
            .map((message) => ({
              id: message.id,
              role: message.role === "user" ? "user" : "assistant",
              content: message.content,
            })),
        );
      })
      .catch((error) => {
        if (!disposed) {
          setHistoryError(describeFailure(error));
        }
      })
      .finally(() => {
        if (!disposed) {
          setIsHistoryLoading(false);
        }
      });

    return () => {
      disposed = true;
    };
  }, [nativeRuntime]);

  useEffect(() => {
    if (!nativeRuntime) {
      return;
    }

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
    if (!nativeRuntime) {
      return;
    }

    let unlisten: (() => void) | undefined;
    let disposed = false;
    listen<ChatStreamDelta>("chat-stream-delta", ({ payload }) => {
      if (payload.requestId !== activeRequestIdRef.current) {
        return;
      }
      activeReplyTextRef.current += payload.content;
      onAvatarCueChange("speaking");
      setMessages((current) =>
        current.map((message) =>
          message.id === `assistant-${payload.requestId}`
            ? { ...message, content: message.content + payload.content }
            : message,
        ),
      );
    }).then((stopListening) => {
      if (disposed) {
        stopListening();
        return;
      }
      unlisten = stopListening;
    });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [nativeRuntime, onAvatarCueChange]);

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
  }, []);

  useLayoutEffect(() => {
    const feed = feedRef.current;
    if (feed) {
      feed.scrollTop = feed.scrollHeight;
    }
  }, [messages, isOpen]);

  const stopSpeech = () => {
    speechGenerationRef.current += 1;
    ttsPlayerRef.current?.stop();
  };

  const speakReply = async (text: string) => {
    const generation = speechGenerationRef.current + 1;
    speechGenerationRef.current = generation;
    try {
      const settings = await invoke<AudioSettings>("get_audio_settings");
      if (generation !== speechGenerationRef.current || !settings.ttsEnabled) {
        return;
      }
      await ttsPlayerRef.current?.speak(text);
    } catch (error) {
      if (generation === speechGenerationRef.current) {
        setTtsError(describeFailure(error));
      }
    }
  };

  const send = async () => {
    const message = draft.trim();
    if (!message || isStreaming || isChatUnavailable) {
      return;
    }
    if (!nativeRuntime) {
      setMessages((current) => [
        ...current,
        {
          id: `error-${Date.now()}`,
          role: "error",
          content: "浏览器预览不能连接 MiMo。请在桌面程序中配置模型后聊天。",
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
      { id: `user-${requestId}`, role: "user", content: message },
      { id: `assistant-${requestId}`, role: "assistant", content: "" },
    ]);

    try {
      const completion = await invoke<ChatStreamCompletion>("start_chat_stream", {
        input: { requestId, message },
      });
      setMessages((current) =>
        current.map((item) =>
          item.id === `assistant-${requestId}` && !item.content
            ? { ...item, content: "这次没有收到可显示的回复。" }
            : item,
        ),
      );
      const persistenceWarning = completion.persistenceWarning;
      if (persistenceWarning) {
        setMessages((current) => [
          ...current,
          {
            id: `persistence-${requestId}`,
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
          item.id === `assistant-${requestId}`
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
    if (!activeRequestId || !nativeRuntime) {
      return;
    }
    try {
      await invoke("cancel_chat_stream", { requestId: activeRequestId });
    } catch (error) {
      setMessages((current) => [
        ...current,
        {
          id: `error-${Date.now()}`,
          role: "error",
          content: describeFailure(error),
        },
      ]);
    }
  };

  const startPtt = async () => {
    if (!nativeRuntime || isStreaming || voiceState !== "idle") {
      return;
    }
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
      if (!pttHeldRef.current) {
        return;
      }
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

  const stopPtt = async () => {
    if (pttTimeoutRef.current !== null) {
      window.clearTimeout(pttTimeoutRef.current);
      pttTimeoutRef.current = null;
    }
    const recording = await recorderRef.current?.stop();
    if (!recording) {
      return;
    }
    setVoiceState("transcribing");
    try {
      const requestId = createRequestId();
      const transcription = await invoke<PttTranscription>("transcribe_ptt", {
        input: { requestId, pcm: Array.from(recording.pcm) },
      });
      setDraft((current) => (current ? `${current}\n${transcription.content}` : transcription.content));
    } catch (error) {
      setVoiceError(describeFailure(error));
    } finally {
      setVoiceState("idle");
    }
  };

  const beginPtt = (button: HTMLButtonElement | null, pointerId: number) => {
    if (voiceState !== "idle") {
      return;
    }
    pttHeldRef.current = true;
    if (button && pointerId >= 0) {
      button.setPointerCapture(pointerId);
    }
    void startPtt();
  };

  const endPtt = () => {
    if (!pttHeldRef.current) {
      return;
    }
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

  return (
    <section
      className={`companion-panel${isOpen ? " companion-panel--chat" : ""}`}
      aria-label="阿洛娜聊天"
    >
      <div className="companion-heading">
        <div>
          <span className="eyebrow">ARONA 4.6</span>
          <h1>{ttsState === "playing" ? "我在说。" : isStreaming ? "我在想…" : "我在。"}</h1>
        </div>
        <div className="companion-heading__actions">
          {ttsState !== "idle" && (
            <button
              className="chat-tts-stop"
              type="button"
              title="停止朗读"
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
            className="chat-toggle"
            type="button"
            aria-expanded={isOpen}
            aria-label={isOpen ? "收起聊天" : "打开聊天"}
            onClick={() => setIsOpen((current) => !current)}
          >
            {isOpen ? <X size={15} aria-hidden="true" /> : <MessageCircle size={15} aria-hidden="true" />}
            <span>{isOpen ? "收起" : "聊天"}</span>
          </button>
        </div>
      </div>

      {!isOpen && (
        <>
          <p className="companion-message">
            {clickThrough ? "鼠标穿透已开启，按 Ctrl+Shift+Y 恢复交互。" : live2dMessage}
          </p>
          <div className="runtime-details" aria-live="polite">
            <span>{live2dStatusLabel}</span>
            <span>v{coreVersion}</span>
            <span>60 FPS</span>
          </div>
        </>
      )}

      {isOpen && (
        <div className="chat-note">
          <div ref={feedRef} className="chat-feed" aria-live="polite" aria-label="聊天记录">
            {isHistoryLoading ? (
              <p className="chat-empty">正在恢复最近的对话…</p>
            ) : historyError ? (
              <p className="chat-empty">聊天记录暂时不可用：{historyError}</p>
            ) : messages.length === 0 ? (
              <p className="chat-empty">想从哪里开始？我会在这里陪你把事情理清楚。</p>
            ) : (
              messages.map((message) => (
                <p
                  key={message.id}
                  className={`chat-bubble chat-bubble--${message.role}${
                    message.role === "assistant" && !message.content
                      ? " chat-bubble--waiting"
                      : ""
                  }`}
                >
                  {message.content || "正在组织语言…"}
                </p>
              ))
            )}
          </div>

          <form className="chat-composer" onSubmit={submit}>
            <textarea
              value={draft}
              rows={2}
              maxLength={16_000}
              placeholder={
                clickThrough
                  ? "请先关闭鼠标穿透"
                  : historyError
                    ? "聊天记录不可用"
                    : isHistoryLoading
                      ? "正在恢复对话…"
                      : "和阿洛娜说点什么…"
              }
              disabled={isChatUnavailable || isStreaming || voiceState === "transcribing"}
              onChange={(event) => setDraft(event.target.value)}
              onKeyDown={handleKeyDown}
            />
            {isStreaming ? (
              <button className="chat-send chat-send--cancel" type="button" onClick={() => void cancel()}>
                <Square size={13} fill="currentColor" aria-hidden="true" />
                <span>停止</span>
              </button>
            ) : (
              <div className="chat-actions">
                <button
                  className={`chat-ptt${voiceState === "recording" ? " chat-ptt--recording" : ""}`}
                  type="button"
                  disabled={isChatUnavailable || voiceState === "transcribing"}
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
                  {voiceState === "recording" ? <Square size={12} fill="currentColor" aria-hidden="true" /> : <Mic size={14} aria-hidden="true" />}
                  <span>{voiceState === "recording" ? "松开" : voiceState === "transcribing" ? "转写中" : "按住说"}</span>
                </button>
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
          <p className="chat-hint">按住说话仅本机转写，松开后回填 · Enter 发送 · 完整对话会加密保存在本机</p>
          {voiceError && <p className="chat-voice-error" role="alert">{voiceError}</p>}
          {ttsError && <p className="chat-voice-error" role="alert">回复播报失败：{ttsError}</p>}
        </div>
      )}
    </section>
  );
}
