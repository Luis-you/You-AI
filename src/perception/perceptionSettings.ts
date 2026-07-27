import { invoke } from "@tauri-apps/api/core";

export type PerceptionMode = "off" | "on_demand" | "assist";

export interface PerceptionSettings {
  mode: PerceptionMode;
  onboardingCompleted: boolean;
  persistenceWarning: string | null;
}

export type PerceptionRuntimeStatus =
  | "disabled"
  | "idle"
  | "assist_idle"
  | "local_observation"
  | "visual_understanding"
  | "assist_observation"
  | "assist_understanding";

export interface ObservationSnapshot {
  capturedAtMs: number;
  frameWidth: number;
  frameHeight: number;
  windowRect: {
    left: number;
    top: number;
    right: number;
    bottom: number;
  };
  windowDpi: number;
  secondaryWindowsExcluded: boolean;
  providerUploadAllowed: boolean;
  safety: {
    scene:
      | "standard"
      | "credentials"
      | "payment"
      | "private_messaging"
      | "blocked_application"
      | "unverified_application";
    blocked: boolean;
    frameSanitized: boolean;
    passwordMaskRegions: Array<{
      left: number;
      top: number;
      right: number;
      bottom: number;
    }>;
    uploadBlockReasons: Array<
      | "sensitive_application"
      | "application_identity_unavailable"
      | "secondary_windows_included"
      | "password_mask_incomplete"
      | "visual_provider_not_connected"
    >;
  };
  uia: {
    totalNodes: number;
    nonPasswordNodesWithBounds: number;
    passwordControls: number;
    passwordControlsRedacted: boolean;
    nonPasswordControlTypeCounts: Record<string, number>;
  };
}

export interface PerceptionRuntime {
  status: PerceptionRuntimeStatus;
  snapshot: ObservationSnapshot | null;
  understanding: {
    content: string;
    model: string;
    completedAtMs: number;
    latencyMs: number;
  } | null;
  visionError: string | null;
}

export const defaultPerceptionSettings: PerceptionSettings = {
  mode: "off",
  onboardingCompleted: false,
  persistenceWarning: null,
};

export function loadPerceptionSettings() {
  return invoke<PerceptionSettings>("get_perception_settings");
}

export function savePerceptionSettings(
  mode: PerceptionMode,
  onboardingCompleted = true,
) {
  return invoke<PerceptionSettings>("save_perception_settings", {
    input: { mode, onboardingCompleted },
  });
}

export function loadPerceptionRuntime() {
  return invoke<PerceptionRuntime>("get_perception_runtime");
}

export function startPerceptionSession() {
  return invoke<PerceptionRuntime>("start_perception_session");
}

export function stopPerceptionSession() {
  return invoke<PerceptionRuntime>("stop_perception_session");
}
