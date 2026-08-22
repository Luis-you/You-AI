import * as PIXI from "pixi.js";
import { ShaderSystem } from "@pixi/core";
import { install } from "@pixi/unsafe-eval";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { cursorPosition, getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useRef } from "react";
import {
  aronaAvatar,
  aronaExpressionParams,
  type AronaExpression,
} from "../live2d/aronaManifest";

install({ ShaderSystem });

export type Live2DStatus = "loading" | "ready" | "error";
export type AvatarCue = "idle" | "thinking" | "focused" | "speaking" | "completed" | "frustrated";

type Live2DCanvasProps = {
  onStatusChange: (status: Live2DStatus, message?: string) => void;
  cue?: AvatarCue;
  expression?: AronaExpression;
  speechLevel?: number | null;
};

type CoreModel = {
  setParameterValueById: (parameterId: string, value: number, weight?: number) => void;
  addParameterValueById: (parameterId: string, value: number, weight?: number) => void;
  getParameterValueById: (parameterId: string) => number;
};

type AronaModel = {
  anchor: { set: (x: number, y: number) => void };
  scale: { set: (value: number) => void };
  x: number;
  y: number;
  internalModel: {
    width: number;
    height: number;
    coreModel: CoreModel;
    focusController: { focus: (x: number, y: number, instant?: boolean) => void; x: number; y: number };
    on: (event: "beforeModelUpdate", listener: () => void) => void;
    off: (event: "beforeModelUpdate", listener: () => void) => void;
  };
  expression: (id: string) => Promise<boolean>;
  destroy: (options?: {
    children?: boolean;
    texture?: boolean;
    baseTexture?: boolean;
  }) => void;
};

const clamp = (value: number) => Math.min(1, Math.max(0, value));

function describeLoadError(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  const resourceError = error as { status?: number; url?: string };
  const normalized = message.toLowerCase();

  if (!(window as Window & { Live2DCubismCore?: unknown }).Live2DCubismCore) {
    return "Cubism Core 未加载，请检查 vendor/live2dcubismcore.min.js。";
  }
  if (normalized.includes("moc") || normalized.includes("invalid moc")) {
    return "阿洛娜模型的 .moc3 加载失败，模型格式或资源路径无效。";
  }
  if (normalized.includes("texture")) {
    return "阿洛娜模型纹理加载失败，请检查两张 8192 纹理文件。";
  }
  if (normalized.includes("404") || normalized.includes("network")) {
    const location = resourceError.url ? " " + resourceError.url : "";
    const status = resourceError.status ? " (HTTP " + resourceError.status + ")" : "";
    return "阿洛娜模型资源加载失败。" + status + location;
  }
  return "Live2D 加载失败：" + message;
}

export function Live2DCanvas({
  onStatusChange,
  cue = "idle",
  expression,
  speechLevel = null,
}: Live2DCanvasProps) {
  const hostRef = useRef<HTMLDivElement>(null);
  const appRef = useRef<PIXI.Application | null>(null);
  const modelRef = useRef<AronaModel | null>(null);
  const speechLevelRef = useRef<number | null>(
    speechLevel === null ? null : clamp(speechLevel),
  );
  const cueRef = useRef<AvatarCue>(cue);
  const expressionRef = useRef<AronaExpression | undefined>(expression);
  const expressionWeightRef = useRef(0);
  const expressionBaselinesRef = useRef<Record<string, number>>({});
  const expressionReadbackLoggedRef = useRef(false);

  useEffect(() => {
    speechLevelRef.current = speechLevel === null ? null : clamp(speechLevel);
  }, [speechLevel]);

  useEffect(() => {
    cueRef.current = cue;
  }, [cue]);

  useEffect(() => {
    // 表情切换：上一表情的参数立即回基线（配件摘下），新表情由每帧逻辑淡入。
    const prev = expressionRef.current;
    const core = modelRef.current?.internalModel.coreModel;
    if (prev && prev !== "neutral" && core) {
      for (const [id] of aronaExpressionParams[prev]) {
        core.setParameterValueById(id, expressionBaselinesRef.current[id] ?? 0);
      }
    }
    expressionRef.current = expression;
    expressionWeightRef.current = 0;
    expressionReadbackLoggedRef.current = false;
    if (expression && expression !== "neutral") {
      void invoke("diag_frontend_log", {
        message: `live2d expression params-applied key=${expression}`,
      }).catch(() => {});
    }
  }, [expression]);

  useEffect(() => {
    const host = hostRef.current;
    if (!host) {
      return;
    }

    let disposed = false;
    let app: PIXI.Application | null = null;
    let render: (() => void) | undefined;
    let model: AronaModel | undefined;
    let cleanupResize: (() => void) | undefined;
    let cleanupPointerTracking: (() => void) | undefined;
    let cleanupParameterControl: (() => void) | undefined;

    onStatusChange("loading", "正在加载阿洛娜 4.6 Live2D 模型…");

    const load = async () => {
      const core = (window as Window & { Live2DCubismCore?: unknown }).Live2DCubismCore;
      if (!core) {
        throw new Error("Cubism Core runtime is unavailable");
      }

      (window as Window & { PIXI?: typeof PIXI }).PIXI = PIXI;
      const { Live2DModel } = await import("pixi-live2d-display/cubism4");
      if (disposed) {
        return;
      }
      Live2DModel.registerTicker(PIXI.Ticker);

      const canvas = document.createElement("canvas");
      canvas.className = "live2d-canvas";
      host.replaceChildren(canvas);
      const pixiApp = new PIXI.Application({
        view: canvas,
        resizeTo: host,
        transparent: true,
        antialias: true,
        autoDensity: true,
        resolution: window.devicePixelRatio || 1,
        powerPreference: "high-performance",
        preserveDrawingBuffer: true,
      });
      app = pixiApp;
      appRef.current = pixiApp;
      pixiApp.ticker.maxFPS = 60;
      render = () => {
        pixiApp.renderer.render(pixiApp.stage);
      };
      PIXI.Ticker.shared.add(render, undefined, PIXI.UPDATE_PRIORITY.LOW);

      const loadedModel = (await Live2DModel.from(aronaAvatar.modelUrl, {
        autoInteract: true,
        autoUpdate: true,
      })) as unknown as AronaModel;
      if (disposed) {
        loadedModel.destroy({ children: true });
        return;
      }

      model = loadedModel;
      modelRef.current = loadedModel;
      loadedModel.anchor.set(0.5, 1);
      pixiApp.stage.addChild(loadedModel as unknown as PIXI.DisplayObject);

      const fitModel = () => {
        if (!loadedModel.internalModel) {
          return;
        }
        const width = host.clientWidth;
        const height = host.clientHeight;
        const scale =
          Math.min(
            (width * 0.94) / loadedModel.internalModel.width,
            (height * 0.95) / loadedModel.internalModel.height,
          );
        loadedModel.scale.set(scale);
        loadedModel.x = width / 2;
        loadedModel.y = height * 0.995;
      };

      fitModel();
      const resizeObserver = new ResizeObserver(fitModel);
      resizeObserver.observe(host);
      cleanupResize = () => resizeObserver.disconnect();

      let gazeX = 0;
      let gazeY = 0;
      let gazeTargetX = 0;
      let gazeTargetY = 0;
      let idleTargetX = 0;
      let idleTargetY = 0;
      let attentionUntil = 0;
      let nextIdleShiftAt = performance.now() + 2_000;
      let blinkStartedAt = 0;
      let nextBlinkAt = performance.now() + 1_500;
      let displayedMouthLevel = 0;
      const activateAttention = (x: number, y: number) => {
        gazeTargetX = Math.max(-0.65, Math.min(0.65, x * 0.65));
        gazeTargetY = Math.max(-0.45, Math.min(0.45, y * 0.55));
        attentionUntil = performance.now() + 1_200 + Math.random() * 1_200;
      };
      const updateGaze = (event: PointerEvent) => {
        const bounds = host.getBoundingClientRect();
        activateAttention(
          ((event.clientX - bounds.left) / bounds.width) * 2 - 1,
          ((event.clientY - bounds.top) / bounds.height) * 2 - 1,
        );
      };
      const clearGaze = () => {
        if (!isTauri()) {
          attentionUntil = performance.now();
        }
      };
      host.addEventListener("pointermove", updateGaze);
      host.addEventListener("pointerleave", clearGaze);
      let attentionTimer: number | undefined;
      let isReadingCursor = false;
      let previousCursor: { x: number; y: number } | undefined;
      const updateFromGlobalCursor = async () => {
        if (!isTauri()) {
          return;
        }

          if (isReadingCursor) {
            return;
          }

          isReadingCursor = true;
          try {
            const appWindow = getCurrentWindow();
            const [cursor, windowPosition, scaleFactor] = await Promise.all([
              cursorPosition(),
              appWindow.outerPosition(),
              appWindow.scaleFactor(),
            ]);
            const bounds = host.getBoundingClientRect();
            const rawX =
              (((cursor.x - windowPosition.x) / scaleFactor - bounds.left) / bounds.width) * 2 - 1;
            const rawY =
              (((cursor.y - windowPosition.y) / scaleFactor - bounds.top) / bounds.height) * 2 - 1;
            const movement = previousCursor
              ? Math.hypot(cursor.x - previousCursor.x, cursor.y - previousCursor.y)
              : 0;
            previousCursor = cursor;

            if (Math.max(Math.abs(rawX), Math.abs(rawY)) < 1.25 && movement > 2) {
              activateAttention(rawX, rawY);
            }
          } catch {
            // 浏览器预览或窗口查询暂时不可用时，保留窗口内指针跟随。
          } finally {
            isReadingCursor = false;
          }
      };

      const updateSoftGaze = () => {
        const now = performance.now();
        if (now >= attentionUntil) {
          if (now >= nextIdleShiftAt) {
            idleTargetX = (Math.random() - 0.5) * 0.28;
            idleTargetY = (Math.random() - 0.5) * 0.16;
            nextIdleShiftAt = now + 2_500 + Math.random() * 2_500;
          }
          gazeTargetX = idleTargetX;
          gazeTargetY = idleTargetY;
        }

        gazeX += (gazeTargetX - gazeX) * 0.12;
        gazeY += (gazeTargetY - gazeY) * 0.12;
        loadedModel.internalModel.focusController.focus(gazeX, -gazeY);
      };

      void updateFromGlobalCursor();
      attentionTimer = window.setInterval(() => {
        void updateFromGlobalCursor();
        updateSoftGaze();
      }, 50);
      cleanupPointerTracking = () => {
        host.removeEventListener("pointermove", updateGaze);
        host.removeEventListener("pointerleave", clearGaze);
        if (attentionTimer !== undefined) {
          window.clearInterval(attentionTimer);
        }
      };

      const applyParameters = () => {
        const now = performance.now();
        if (!blinkStartedAt && now >= nextBlinkAt) {
          blinkStartedAt = now;
        }
        const blinkProgress = blinkStartedAt ? (now - blinkStartedAt) / 180 : 0;
        const blinkValue = blinkProgress
          ? Math.min(1, Math.abs(blinkProgress - 0.5) * 2)
          : 1;
        if (blinkProgress >= 1) {
          blinkStartedAt = 0;
          nextBlinkAt = now + 2_500 + Math.random() * 2_500;
        }

        const coreModel = loadedModel.internalModel.coreModel;
        const cue = cueRef.current;
        const speakingMotion = cue === "speaking" ? (Math.sin(now / 92) + 1) / 2 : 0;
        const thinkingTilt = cue === "thinking" ? -8 : 0;
        const thinkingBodyTurn = cue === "thinking" ? 3 : 0;
        const focusedTilt = cue === "focused" ? -3 : 0;
        const focusedBodyTurn = cue === "focused" ? 1.5 : 0;
        const speakingNod = cue === "speaking" ? Math.sin(now / 170) * 1.1 : 0;
        const completionNod = cue === "completed" ? Math.sin(now / 120) * 2.1 : 0;
        const frustratedTilt = cue === "frustrated" ? 5 : 0;
        coreModel.setParameterValueById(aronaAvatar.parameters.eyeLeftOpen, blinkValue);
        coreModel.setParameterValueById(aronaAvatar.parameters.eyeRightOpen, blinkValue);
        coreModel.setParameterValueById(aronaAvatar.parameters.mouseTrackX, gazeX);
        coreModel.setParameterValueById(aronaAvatar.parameters.mouseTrackY, gazeY);
        const breathPhase = Math.sin(now / 1_800);
        coreModel.setParameterValueById(
          aronaAvatar.parameters.breath,
          0.5 + breathPhase * 0.25,
        );
        coreModel.addParameterValueById(aronaAvatar.parameters.angleY, breathPhase * 1.2);
        coreModel.addParameterValueById(aronaAvatar.parameters.bodyAngleY, breathPhase * 1.8);
        coreModel.addParameterValueById(
          aronaAvatar.parameters.angleZ,
          thinkingTilt + focusedTilt + frustratedTilt,
        );
        coreModel.addParameterValueById(
          aronaAvatar.parameters.bodyAngleX,
          thinkingBodyTurn + focusedBodyTurn,
        );
        coreModel.addParameterValueById(
          aronaAvatar.parameters.angleY,
          speakingNod + completionNod,
        );
        // 表情参数直写：每帧按权重淡入（SDK expression() 在本模型上效果不持久，
        // 表情动作出队后即被 loadParam 擦除；此处与眨眼/视线同机制，帧帧生效）。
        const activeExpression = expressionRef.current;
        const weightTarget = activeExpression && activeExpression !== "neutral" ? 1 : 0;
        expressionWeightRef.current += (weightTarget - expressionWeightRef.current) * 0.14;
        if (activeExpression && activeExpression !== "neutral" && expressionWeightRef.current > 0.001) {
          const weight = expressionWeightRef.current;
          for (const [id, value] of aronaExpressionParams[activeExpression]) {
            coreModel.setParameterValueById(
              id,
              (expressionBaselinesRef.current[id] ?? 0) + value * weight,
            );
          }
          // 一次性同帧回读：确认写入在当帧未被 loadParam 擦除。
          if (weight > 0.9 && !expressionReadbackLoggedRef.current) {
            expressionReadbackLoggedRef.current = true;
            const [probeId] = aronaExpressionParams[activeExpression][0];
            void invoke("diag_frontend_log", {
              message: `expression readback key=${activeExpression} ${probeId}=${coreModel.getParameterValueById(probeId)}`,
            }).catch(() => {});
          }
        }
        const mouthTarget =
          speechLevelRef.current ??
          (cue === "speaking" ? 0.14 + speakingMotion * 0.42 : 0);
        const mouthSmoothing = mouthTarget > displayedMouthLevel ? 0.52 : 0.24;
        displayedMouthLevel += (mouthTarget - displayedMouthLevel) * mouthSmoothing;
        if (mouthTarget === 0 && displayedMouthLevel < 0.005) {
          displayedMouthLevel = 0;
        }
        coreModel.setParameterValueById(
          aronaAvatar.parameters.mouthOpen,
          displayedMouthLevel,
        );
      };
      loadedModel.internalModel.on("beforeModelUpdate", applyParameters);
      cleanupParameterControl = () =>
        loadedModel.internalModel.off("beforeModelUpdate", applyParameters);

      // 捕获全部表情参数的基线值（含模型自带的静态腮红等非零默认），
      // 表情淡出/切换时据此恢复，而不是写死 0。
      for (const params of Object.values(aronaExpressionParams)) {
        for (const [id] of params) {
          if (!(id in expressionBaselinesRef.current)) {
            expressionBaselinesRef.current[id] =
              loadedModel.internalModel.coreModel.getParameterValueById(id);
          }
        }
      }

      onStatusChange("ready", "阿洛娜 4.6 已加载，Live2D 渲染正常。");
    };

    load().catch((error: unknown) => {
      if (!disposed) {
        onStatusChange("error", describeLoadError(error));
      }
    });

    return () => {
      disposed = true;
      if (render) {
        PIXI.Ticker.shared.remove(render);
      }
      cleanupResize?.();
      cleanupPointerTracking?.();
      cleanupParameterControl?.();
      model?.destroy({ children: true });
      app?.destroy(true, {
        children: true,
        texture: true,
        baseTexture: true,
      });
      if (appRef.current === app) {
        appRef.current = null;
      }
      if (modelRef.current === model) {
        modelRef.current = null;
      }
      host.replaceChildren();
    };
  }, [onStatusChange]);

  return <div ref={hostRef} className="live2d-host" aria-label="阿洛娜 4.6 Live2D 模型" />;
}
