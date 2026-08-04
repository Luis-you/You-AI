import { invoke, isTauri } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Eye,
  EyeOff,
  GripHorizontal,
  Minus,
  MousePointer2,
  Settings2,
  ShieldCheck,
  X,
} from "lucide-react";
import { type MouseEvent, useCallback, useEffect, useRef, useState } from "react";
import { ChatPanel } from "./components/ChatPanel";
import {
  Live2DCanvas,
  type AvatarCue,
  type Live2DStatus,
} from "./components/Live2DCanvas";
import { SettingsWindow } from "./components/SettingsWindow";
import { TaskStatusPanel } from "./components/TaskStatusPanel";
import type { AronaExpression } from "./live2d/aronaManifest";
import { describeVisionFailure } from "./perception/chatPerception";
import {
  loadPerceptionSettings,
  loadPerceptionRuntime,
  savePerceptionSettings,
  startPerceptionSession,
  stopPerceptionSession,
  type PerceptionMode,
  type PerceptionRuntime,
} from "./perception/perceptionSettings";
import "./App.css";

type ProactivePrompt = {
  id: string;
  reasonCode: "session_check_in" | "observation_insight";
  message: string;
  /** P8-002 预留：点「去聊天」时随轮次注入的观察摘要（不可信数据）。 */
  contextSummary?: string | null;
};

type CronReminder = {
  jobId: string;
  jobName: string;
  prompt: string;
  scheduledAtMs: number;
};

function describeSnapshot(runtime: PerceptionRuntime): string {
  const safety = runtime.snapshot?.safety;
  if (!safety) return "按需 · 点击观察";
  if (safety.uploadBlockReasons.includes("visual_provider_not_connected")) {
    return `视觉模型未配置 · 遮罩 ${safety.passwordMaskRegions.length}`;
  }
  const sceneLabel = {
    standard: "本地已过滤",
    credentials: "凭据窗口已阻断",
    payment: "支付窗口已阻断",
    private_messaging: "私聊窗口已阻断",
    blocked_application: "黑名单窗口已阻断",
    unverified_application: "无法安全过滤",
  }[safety.scene];
  return `${sceneLabel} · 遮罩 ${safety.passwordMaskRegions.length}`;
}

function describePerceptionStatus(runtime: PerceptionRuntime): string {
  if (runtime.status === "disabled") return "当前关闭";
  if (runtime.status === "local_observation") return "正在本地捕获";
  if (runtime.status === "visual_understanding") return "视觉模型正在理解";
  if (runtime.status === "assist_observation") return "辅助 · 本地检查中";
  if (runtime.status === "assist_understanding") return "辅助 · 正在理解变化";
  if (runtime.understanding) {
    const elapsed = (runtime.understanding.latencyMs / 1000).toFixed(1);
    return runtime.status === "assist_idle" ? `辅助 · 上次理解 ${elapsed} 秒` : `已看懂 · ${elapsed} 秒`;
  }
  if (runtime.visionError) {
    const failure = describeVisionFailure(runtime.visionError);
    return runtime.status === "assist_idle" ? `辅助 · ${failure}` : failure;
  }
  if (runtime.status === "assist_idle") {
    return runtime.snapshot ? "辅助 · 等待明显变化" : "辅助 · 等待首次检查";
  }
  return describeSnapshot(runtime);
}

function App() {
  if (!isTauri()) {
    return <PetWindow />;
  }
  const label = getCurrentWindow().label;
  if (label === "settings") {
    return <SettingsWindow />;
  }
  if (label === "chat") {
    return <DetailedChatWindow />;
  }
  return <PetWindow />;
}

function DetailedChatWindow() {
  const relayCue = useCallback((cue: AvatarCue) => {
    void emit("avatar-cue-changed", cue);
  }, []);
  const relaySpeechLevel = useCallback((level: number | null) => {
    void emit("avatar-speech-level-changed", level);
  }, []);

  return (
    <ChatPanel
      variant="detail"
      onAvatarCueChange={relayCue}
      onSpeechLevelChange={relaySpeechLevel}
    />
  );
}

function PetWindow() {
  const [live2dStatus, setLive2dStatus] = useState<Live2DStatus>("loading");
  const [avatarCue, setAvatarCue] = useState<AvatarCue>("idle");
  const [emotionExpression, setEmotionExpression] = useState<AronaExpression>("neutral");
  const [speechLevel, setSpeechLevel] = useState<number | null>(null);
  const [clickThrough, setClickThrough] = useState(false);
  const [windowError, setWindowError] = useState<string | null>(null);
  const [isChangingClickThrough, setIsChangingClickThrough] = useState(false);
  const [showPerceptionOnboarding, setShowPerceptionOnboarding] = useState(false);
  const [isSavingPerceptionChoice, setIsSavingPerceptionChoice] = useState(false);
  const [perceptionOnboardingError, setPerceptionOnboardingError] = useState<string | null>(null);
  const [perceptionRuntime, setPerceptionRuntime] = useState<PerceptionRuntime>({
    status: "disabled",
    snapshot: null,
    understanding: null,
    visionError: null,
  });
  const [isChangingPerception, setIsChangingPerception] = useState(false);
  const [proactivePrompt, setProactivePrompt] = useState<ProactivePrompt | null>(null);
  const [cronReminder, setCronReminder] = useState<CronReminder | null>(null);
  const cronReminderTimerRef = useRef<number | null>(null);
  const nativeRuntime = isTauri();
  const live2dStatusLabel =
    live2dStatus === "ready"
      ? "Live2D 就绪"
      : live2dStatus === "error"
        ? "Live2D 不可用"
        : "正在加载 Live2D";
  const perceptionStatusLabel = describePerceptionStatus(perceptionRuntime);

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

  useEffect(() => {
    if (!nativeRuntime) return;

    let disposed = false;
    const poll = () => {
      void invoke<ProactivePrompt | null>("poll_proactive_prompt")
        .then((prompt) => {
          if (!disposed && prompt) setProactivePrompt(prompt);
        })
        .catch(() => {
          // 主动交流不可用时静默降级，不能影响桌宠主窗口。
        });
    };
    poll();
    const timer = window.setInterval(poll, 60_000);
    return () => {
      disposed = true;
      window.clearInterval(timer);
    };
  }, [nativeRuntime]);

  useEffect(() => {
    if (!nativeRuntime) return;

    let disposed = false;
    const refreshEmotionPresentation = () => {
      void invoke<{ expression: AronaExpression }>("get_emotion_presentation")
        .then((presentation) => {
          if (!disposed) setEmotionExpression(presentation.expression);
        })
        .catch(() => {
          // 情绪呈现不可用时保持 neutral，不能影响聊天或 Live2D 主渲染。
        });
    };
    refreshEmotionPresentation();
    const timer = window.setInterval(refreshEmotionPresentation, 1_000);
    return () => {
      disposed = true;
      window.clearInterval(timer);
    };
  }, [nativeRuntime]);

  useEffect(() => {
    if (!nativeRuntime) return;

    void Promise.all([loadPerceptionSettings(), loadPerceptionRuntime()])
      .then(([settings, runtime]) => {
        setShowPerceptionOnboarding(!settings.onboardingCompleted);
        setPerceptionRuntime(runtime);
      })
      .catch(() => {
        setShowPerceptionOnboarding(false);
        setWindowError("无法读取屏幕感知设置，已保持关闭");
      });
  }, [nativeRuntime]);

  useEffect(() => {
    if (!nativeRuntime) return;

    let stopRuntime: (() => void) | undefined;
    let disposed = false;
    void listen<PerceptionRuntime>("perception-runtime-changed", ({ payload }) => {
      setPerceptionRuntime(payload);
      setWindowError(null);
    }).then((unlisten) => {
      if (disposed) unlisten();
      else stopRuntime = unlisten;
    });

    return () => {
      disposed = true;
      stopRuntime?.();
    };
  }, [nativeRuntime]);

  useEffect(() => {
    if (!nativeRuntime) {
      return;
    }

    let stopCue: (() => void) | undefined;
    let stopSpeechLevel: (() => void) | undefined;
    let disposed = false;
    void listen<AvatarCue>("avatar-cue-changed", ({ payload }) => {
      setAvatarCue(payload);
    }).then((unlisten) => {
      if (disposed) {
        unlisten();
      } else {
        stopCue = unlisten;
      }
    });
    void listen<number | null>("avatar-speech-level-changed", ({ payload }) => {
      setSpeechLevel(payload);
    }).then((unlisten) => {
      if (disposed) {
        unlisten();
      } else {
        stopSpeechLevel = unlisten;
      }
    });

    return () => {
      disposed = true;
      stopCue?.();
      stopSpeechLevel?.();
    };
  }, [nativeRuntime]);

  useEffect(() => {
    if (!nativeRuntime) {
      return;
    }

    let disposed = false;
    void listen<CronReminder>("cron-reminder", ({ payload }) => {
      if (disposed) return;
      setCronReminder(payload);
      if (cronReminderTimerRef.current) window.clearTimeout(cronReminderTimerRef.current);
      cronReminderTimerRef.current = window.setTimeout(() => {
        if (!disposed) setCronReminder(null);
      }, 30_000);
    }).then((unlisten) => {
      if (disposed) unlisten();
    });

    return () => {
      disposed = true;
      if (cronReminderTimerRef.current) window.clearTimeout(cronReminderTimerRef.current);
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
      if (enabled && proactivePrompt) {
        void invoke<boolean>("respond_to_proactive_prompt", {
          promptId: proactivePrompt.id,
          feedback: "dismiss",
        });
        setProactivePrompt(null);
      }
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

  const respondToProactivePrompt = async (feedback: "dismiss" | "open_chat") => {
    const prompt = proactivePrompt;
    if (!prompt) return;

    try {
      const accepted = await invoke<boolean>("respond_to_proactive_prompt", {
        promptId: prompt.id,
        feedback,
      });
      setProactivePrompt(null);
      if (accepted && feedback === "open_chat") {
        await invoke("open_chat_window");
      }
    } catch {
      setProactivePrompt(null);
      setWindowError("无法处理主动提醒，已保持安静。");
    }
  };

  const dismissCronReminder = () => {
    setCronReminder(null);
    if (cronReminderTimerRef.current) {
      window.clearTimeout(cronReminderTimerRef.current);
      cronReminderTimerRef.current = null;
    }
  };

  const completePerceptionOnboarding = async (mode: PerceptionMode) => {
    setIsSavingPerceptionChoice(true);
    setPerceptionOnboardingError(null);
    try {
      await savePerceptionSettings(mode);
      setPerceptionRuntime(await loadPerceptionRuntime());
      setShowPerceptionOnboarding(false);
    } catch {
      setPerceptionOnboardingError("选择未能保存，屏幕感知仍保持关闭。");
    } finally {
      setIsSavingPerceptionChoice(false);
    }
  };

  const togglePerceptionSession = async () => {
    const active = perceptionRuntime.status === "local_observation"
      || perceptionRuntime.status === "visual_understanding";
    setIsChangingPerception(true);
    if (!active) {
      const observation = startPerceptionSession();
      setIsChangingPerception(false);
      try {
        setPerceptionRuntime(await observation);
        setWindowError(null);
      } catch (error) {
        setWindowError(error instanceof Error ? error.message : String(error));
      }
      return;
    }
    try {
      const runtime = await stopPerceptionSession();
      setPerceptionRuntime(runtime);
      setWindowError(null);
    } catch (error) {
      setWindowError(error instanceof Error ? error.message : String(error));
    } finally {
      setIsChangingPerception(false);
    }
  };

  const perceptionActive = perceptionRuntime.status === "local_observation"
    || perceptionRuntime.status === "visual_understanding";
  const perceptionAssistBusy = perceptionRuntime.status === "assist_observation"
    || perceptionRuntime.status === "assist_understanding";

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
            className={`status-dot status-dot--${live2dStatus}`}
            aria-hidden="true"
          />
          <span>{live2dStatusLabel}</span>
        </div>

        <button
          className={`perception-trigger perception-trigger--${perceptionRuntime.status}`}
          type="button"
          disabled={!nativeRuntime || isChangingPerception || perceptionAssistBusy}
          aria-pressed={perceptionActive}
          title={perceptionRuntime.understanding?.content ?? perceptionRuntime.visionError ?? undefined}
          onClick={() => void togglePerceptionSession()}
        >
          {perceptionActive ? <X size={14} aria-hidden="true" /> : <Eye size={14} aria-hidden="true" />}
          <span>
            <strong>{perceptionActive ? "停止观察" : "观察"}</strong>
            <small>{perceptionStatusLabel}</small>
          </span>
        </button>

        {proactivePrompt && (
          <section className="proactive-prompt" role="status" aria-live="polite">
            <span>阿洛娜的小提醒</span>
            <p>{proactivePrompt.message}</p>
            <footer>
              <button type="button" onClick={() => void respondToProactivePrompt("dismiss")}>稍后</button>
              <button type="button" onClick={() => void respondToProactivePrompt("open_chat")}>去聊天</button>
            </footer>
          </section>
        )}

        {cronReminder && (
          <section className="cron-reminder" role="status" aria-live="polite">
            <span>定时提醒</span>
            <p>{cronReminder.prompt}</p>
            <footer>
              <button type="button" onClick={dismissCronReminder}>知道了</button>
            </footer>
          </section>
        )}

        <div className="avatar-canvas-wrap">
          <Live2DCanvas
            onStatusChange={setLive2dStatus}
            cue={avatarCue}
            expression={emotionExpression}
            speechLevel={speechLevel}
          />
        </div>

        <TaskStatusPanel />

        <ChatPanel
          clickThrough={clickThrough}
          onAvatarCueChange={setAvatarCue}
          onSpeechLevelChange={setSpeechLevel}
        />
      </main>

      {windowError && (
        <div className="window-error" role="alert">
          {windowError}
        </div>
      )}

      {showPerceptionOnboarding && (
        <div className="perception-onboarding-backdrop" role="presentation">
          <section className="perception-onboarding" role="dialog" aria-modal="true" aria-labelledby="perception-onboarding-title">
            <span className="perception-onboarding__eyebrow">初次见面 · 隐私选择</span>
            <h2 id="perception-onboarding-title">要让阿洛娜看见你的屏幕吗？</h2>
            <p>你可以只在需要时主动观察，也可以开启低频辅助；原图不落盘，通过本地安全检查后才会发送给视觉模型。</p>
            <div className="perception-onboarding__choices">
              <button type="button" disabled={isSavingPerceptionChoice} onClick={() => void completePerceptionOnboarding("on_demand")}>
                <Eye size={17} aria-hidden="true" />
                <span><strong>需要时再看</strong><small>以后由你主动发起观察</small></span>
              </button>
              <button type="button" disabled={isSavingPerceptionChoice} onClick={() => void completePerceptionOnboarding("assist")}>
                <Eye size={17} aria-hidden="true" />
                <span><strong>开启低频辅助</strong><small>本地检测明显变化后，限频发送离散单帧</small></span>
              </button>
              <button type="button" disabled={isSavingPerceptionChoice} onClick={() => void completePerceptionOnboarding("off")}>
                <ShieldCheck size={17} aria-hidden="true" />
                <span><strong>保持关闭</strong><small>跳过并保持默认关闭</small></span>
              </button>
            </div>
            {perceptionOnboardingError && <p className="perception-onboarding__error" role="alert">{perceptionOnboardingError}</p>}
          </section>
        </div>
      )}

    </div>
  );
}

export default App;
