import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { MessageCircle, SendHorizontal, Square, X } from "lucide-react";
import {
  type FormEvent,
  type KeyboardEvent,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";

type ChatStreamDelta = {
  requestId: string;
  content: string;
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
}: ChatPanelProps) {
  const [isOpen, setIsOpen] = useState(false);
  const [draft, setDraft] = useState("");
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [activeRequestId, setActiveRequestId] = useState<string | null>(null);
  const feedRef = useRef<HTMLDivElement>(null);
  const nativeRuntime = isTauri();
  const isStreaming = activeRequestId !== null;

  useEffect(() => {
    if (!nativeRuntime) {
      return;
    }

    let unlisten: (() => void) | undefined;
    let disposed = false;
    listen<ChatStreamDelta>("chat-stream-delta", ({ payload }) => {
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
  }, [nativeRuntime]);

  useLayoutEffect(() => {
    const feed = feedRef.current;
    if (feed) {
      feed.scrollTop = feed.scrollHeight;
    }
  }, [messages, isOpen]);

  const send = async () => {
    const message = draft.trim();
    if (!message || isStreaming) {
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

    const requestId = createRequestId();
    setDraft("");
    setActiveRequestId(requestId);
    setMessages((current) => [
      ...current,
      { id: `user-${requestId}`, role: "user", content: message },
      { id: `assistant-${requestId}`, role: "assistant", content: "" },
    ]);

    try {
      await invoke("start_chat_stream", { input: { requestId, message } });
      setMessages((current) =>
        current.map((item) =>
          item.id === `assistant-${requestId}` && !item.content
            ? { ...item, content: "这次没有收到可显示的回复。" }
            : item,
        ),
      );
    } catch (error) {
      setMessages((current) =>
        current.map((item) =>
          item.id === `assistant-${requestId}`
            ? { ...item, role: "error", content: describeFailure(error) }
            : item,
        ),
      );
    } finally {
      setActiveRequestId((current) => (current === requestId ? null : current));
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
          <h1>{isStreaming ? "我在想…" : "我在。"}</h1>
        </div>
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
            {messages.length === 0 ? (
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
              placeholder={clickThrough ? "请先关闭鼠标穿透" : "和阿洛娜说点什么…"}
              disabled={clickThrough || isStreaming}
              onChange={(event) => setDraft(event.target.value)}
              onKeyDown={handleKeyDown}
            />
            {isStreaming ? (
              <button className="chat-send chat-send--cancel" type="button" onClick={() => void cancel()}>
                <Square size={13} fill="currentColor" aria-hidden="true" />
                <span>停止</span>
              </button>
            ) : (
              <button className="chat-send" type="submit" disabled={clickThrough || !draft.trim()}>
                <SendHorizontal size={15} aria-hidden="true" />
                <span>发送</span>
              </button>
            )}
          </form>
          <p className="chat-hint">Enter 发送 · Shift + Enter 换行 · 本阶段不保存聊天内容</p>
        </div>
      )}
    </section>
  );
}
