export type AudioSettings = {
  microphoneEnabled: boolean;
  inputDeviceId: string | null;
  recognitionLanguage: "zh" | "auto";
  ttsEnabled: boolean;
  ttsVoice: "冰糖";
  ttsEngine: "mimo" | "local_cosy_voice";
  localTtsUrl: string;
  persistenceWarning: string | null;
};

export type AudioInputDevice = {
  deviceId: string;
  label: string;
};

export const defaultAudioSettings: AudioSettings = {
  microphoneEnabled: true,
  inputDeviceId: null,
  recognitionLanguage: "zh",
  ttsEnabled: false,
  ttsVoice: "冰糖",
  ttsEngine: "mimo",
  localTtsUrl: "http://127.0.0.1:17860",
  persistenceWarning: null,
};

export async function listAudioInputDevices(): Promise<AudioInputDevice[]> {
  if (!navigator.mediaDevices?.enumerateDevices) {
    throw new Error("当前运行环境不支持读取麦克风设备。");
  }

  const devices = await navigator.mediaDevices.enumerateDevices();
  let fallbackIndex = 0;
  return devices
    .filter((device) => device.kind === "audioinput")
    .map((device) => {
      fallbackIndex += 1;
      return {
        deviceId: device.deviceId,
        label: device.label || `麦克风 ${fallbackIndex}`,
      };
    });
}

export function describeMicrophoneError(error: unknown): string {
  if (error instanceof DOMException) {
    if (error.name === "NotAllowedError" || error.name === "SecurityError") {
      return "麦克风权限被拒绝。请在 Windows 设置中允许 You AI 使用麦克风后重试。";
    }
    if (error.name === "NotFoundError" || error.name === "OverconstrainedError") {
      return "所选麦克风当前不可用。请在阿洛娜的房间中刷新设备或改用系统默认麦克风。";
    }
    if (error.name === "NotReadableError") {
      return "麦克风正被其他程序独占，请关闭占用后重试。";
    }
  }

  const message = error instanceof Error ? error.message : String(error);
  return message || "无法开始麦克风采集，请检查声音设置后重试。";
}
