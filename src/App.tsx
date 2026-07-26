import { invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  EyeOff,
  GripHorizontal,
  Minus,
  MousePointer2,
  Settings2,
  X,
} from "lucide-react";
import { type MouseEvent, useCallback, useEffect, useState } from "react";
import { Live2DCanvas, type Live2DStatus } from "./components/Live2DCanvas";
import { SettingsWindow } from "./components/SettingsWindow";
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

function App() {
  return isTauri() && getCurrentWindow().label === "settings" ? <SettingsWindow /> : <PetWindow />;
}

function PetWindow() {
  const [coreStatus, setCoreStatus] = useState<CoreStatus | null>(null);
  const [live2dStatus, setLive2dStatus] = useState<Live2DStatus>("loading");
  const [live2dMessage, setLive2dMessage] = useState("正在连接 Live2D 渲染器…");
  const [clickThrough, setClickThrough] = useState(false);
  const [windowError, setWindowError] = useState<string | null>(null);
  const [isChangingClickThrough, setIsChangingClickThrough] = useState(false);
  const nativeRuntime = isTauri();

  const handleLive2dStatus = useCallback(
    (status: Live2DStatus, message?: string) => {
      setLive2dStatus(status);
      if (message) {
        setLive2dMessage(message);
      }
    },
    [],
  );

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

  const openSettings = () => {
    invoke("open_settings_window").catch(() => setWindowError("无法打开设置窗口"));
  };

  const currentState = live2dStatus;
  const currentStatusLabel =
    live2dStatus === "ready"
      ? "Live2D 就绪"
      : live2dStatus === "error"
        ? "Live2D 不可用"
        : "正在加载 Live2D";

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
            className="icon-button"
            type="button"
            title="设置"
            aria-label="打开设置"
            onClick={openSettings}
          >
            <Settings2 size={16} aria-hidden="true" />
          </button>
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
          <span>{currentStatusLabel}</span>
        </div>

        <div className="avatar-canvas-wrap">
          <Live2DCanvas onStatusChange={handleLive2dStatus} />
        </div>

        <section className="companion-panel" aria-label="桌宠状态">
          <div className="companion-heading">
            <div>
              <span className="eyebrow">ARONA 4.6</span>
              <h1>我在。</h1>
            </div>
            <span className="phase-label">P0-004</span>
          </div>

          <p className="companion-message">
            {clickThrough ? "鼠标穿透已开启，按 Ctrl+Shift+Y 恢复交互。" : live2dMessage}
          </p>

          <div className="runtime-details" aria-live="polite">
            <span>{coreStatus?.appName ?? "You AI"}</span>
            <span>v{coreStatus?.version ?? "0.1.0"}</span>
            <span>60 FPS</span>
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
