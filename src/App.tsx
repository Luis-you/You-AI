import { invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { EyeOff, GripHorizontal, Minus, MousePointer2, X } from "lucide-react";
import { type MouseEvent, useEffect, useState } from "react";
import "./App.css";

type CoreState = "ready" | "preview" | "error";

type CoreStatus = {
  appName: string;
  version: string;
  state: CoreState;
};

const browserPreviewStatus: CoreStatus = {
  appName: "You AI",
  version: "0.1.0",
  state: "preview",
};

const statusLabels: Record<CoreState | "loading", string> = {
  ready: "核心就绪",
  preview: "浏览器预览",
  error: "核心不可用",
  loading: "正在连接",
};

function App() {
  const [coreStatus, setCoreStatus] = useState<CoreStatus | null>(null);
  const [clickThrough, setClickThrough] = useState(false);
  const [windowError, setWindowError] = useState<string | null>(null);
  const [isChangingClickThrough, setIsChangingClickThrough] = useState(false);
  const nativeRuntime = isTauri();

  useEffect(() => {
    if (!nativeRuntime) {
      setCoreStatus(browserPreviewStatus);
      return;
    }

    invoke<CoreStatus>("get_core_status")
      .then(setCoreStatus)
      .catch(() =>
        setCoreStatus({ ...browserPreviewStatus, state: "error" }),
      );
  }, [nativeRuntime]);

  useEffect(() => {
    if (!nativeRuntime) {
      return;
    }

    const appWindow = getCurrentWindow();
    let unlisten: (() => void) | undefined;
    let disposed = false;

    invoke<boolean>("get_click_through").then(setClickThrough).catch(() => {
      setWindowError("无法读取鼠标穿透状态");
    });

    appWindow
      .listen<boolean>("click-through-changed", ({ payload }) => {
        setClickThrough(payload);
        setWindowError(null);
      })
      .then((stopListening) => {
        if (disposed) {
          stopListening();
          return;
        }
        unlisten = stopListening;
      })
      .catch(() => setWindowError("无法监听窗口状态"));

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [nativeRuntime]);

  const minimizeWindow = async () => {
    try {
      await getCurrentWindow().minimize();
    } catch {
      setWindowError("窗口最小化失败");
    }
  };

  const startDragging = (event: MouseEvent<HTMLElement>) => {
    if (
      !nativeRuntime ||
      event.button !== 0 ||
      (event.target as HTMLElement).closest("button")
    ) {
      return;
    }

    getCurrentWindow()
      .startDragging()
      .catch(() => setWindowError("窗口拖动失败"));
  };

  const closeWindow = async () => {
    try {
      await getCurrentWindow().close();
    } catch {
      setWindowError("窗口关闭失败");
    }
  };

  const toggleClickThrough = async () => {
    setIsChangingClickThrough(true);
    try {
      const enabled = await invoke<boolean>("set_click_through", {
        enabled: !clickThrough,
      });
      setClickThrough(enabled);
      setWindowError(null);
    } catch {
      setWindowError("鼠标穿透切换失败");
    } finally {
      setIsChangingClickThrough(false);
    }
  };

  const currentState = coreStatus?.state ?? "loading";

  return (
    <div className="app-shell">
      <header
        className="window-bar"
        data-tauri-drag-region
        onMouseDown={startDragging}
      >
        <div className="drag-handle" data-tauri-drag-region>
          <GripHorizontal size={17} aria-hidden="true" />
          <span data-tauri-drag-region>You AI</span>
        </div>

        <div className="window-actions">
          <button
            className={`icon-button${clickThrough ? " icon-button--active" : ""}`}
            type="button"
            title={
              clickThrough
                ? "关闭鼠标穿透 (Ctrl+Shift+Y)"
                : "开启鼠标穿透 (Ctrl+Shift+Y)"
            }
            aria-label={clickThrough ? "关闭鼠标穿透" : "开启鼠标穿透"}
            aria-pressed={clickThrough}
            disabled={!nativeRuntime || isChangingClickThrough}
            onClick={toggleClickThrough}
          >
            {clickThrough ? (
              <EyeOff size={16} aria-hidden="true" />
            ) : (
              <MousePointer2 size={16} aria-hidden="true" />
            )}
          </button>
          <button
            className="icon-button"
            type="button"
            title="最小化"
            aria-label="最小化"
            disabled={!nativeRuntime}
            onClick={minimizeWindow}
          >
            <Minus size={16} aria-hidden="true" />
          </button>
          <button
            className="icon-button icon-button--danger"
            type="button"
            title="关闭"
            aria-label="关闭"
            disabled={!nativeRuntime}
            onClick={closeWindow}
          >
            <X size={16} aria-hidden="true" />
          </button>
        </div>
      </header>

      <main className="pet-stage" data-tauri-drag-region>
        <div className="stage-badge" data-tauri-drag-region>
          <span
            className={`status-dot status-dot--${currentState}`}
            aria-hidden="true"
          />
          <span>{statusLabels[currentState]}</span>
        </div>

        <div className="avatar-placeholder" aria-hidden="true">
          <div className="avatar-mark">辉夜</div>
          <span>mao_pro 待加载</span>
        </div>

        <section className="companion-panel" aria-label="桌宠状态">
          <div className="companion-heading">
            <div>
              <span className="eyebrow">KAGUYA</span>
              <h1>我在。</h1>
            </div>
            <span className="phase-label">P0-002</span>
          </div>

          <p className="companion-message">
            {clickThrough
              ? "鼠标穿透已开启，按 Ctrl+Shift+Y 恢复交互。"
              : "透明窗口已就绪，可以拖动到桌面任意位置。"}
          </p>

          <div className="runtime-details" aria-live="polite">
            <span>{coreStatus?.appName ?? "You AI"}</span>
            <span>v{coreStatus?.version ?? "0.1.0"}</span>
          </div>
        </section>
      </main>

      {windowError && (
        <div className="window-error" role="alert">
          {windowError}
        </div>
      )}
    </div>
  );
}

export default App;
