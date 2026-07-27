import { invoke } from "@tauri-apps/api/core";

export type TtsPlaybackState = "idle" | "synthesizing" | "playing";

type TtsSynthesis = {
  requestId: string;
  audioBase64: string;
  latencyMs: number;
};

type TtsPlayerOptions = {
  onStateChange: (state: TtsPlaybackState) => void;
  onError: (message: string) => void;
};

const createRequestId = () =>
  typeof crypto.randomUUID === "function"
    ? crypto.randomUUID()
    : `tts-${Date.now()}-${Math.random().toString(36).slice(2)}`;

function describePlaybackError(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  return message || "回复语音播放失败，请检查 TTS 设置后重试。";
}

function decodeBase64(encoded: string): ArrayBuffer {
  const binary = atob(encoded);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index);
  }
  return bytes.buffer;
}

export class TtsPlayer {
  private generation = 0;
  private activeRequestId: string | null = null;
  private audio: HTMLAudioElement | null = null;
  private objectUrl: string | null = null;
  private state: TtsPlaybackState = "idle";

  constructor(private readonly options: TtsPlayerOptions) {}

  async speak(text: string): Promise<void> {
    this.stop();
    const generation = this.generation;
    const requestId = createRequestId();
    this.activeRequestId = requestId;
    this.setState("synthesizing");

    try {
      const synthesis = await invoke<TtsSynthesis>("synthesize_tts", {
        input: { requestId, text },
      });
      if (generation !== this.generation || synthesis.requestId !== requestId) {
        return;
      }

      this.activeRequestId = null;
      const wav = decodeBase64(synthesis.audioBase64);
      const objectUrl = URL.createObjectURL(new Blob([wav], { type: "audio/wav" }));
      const audio = new Audio(objectUrl);
      this.objectUrl = objectUrl;
      this.audio = audio;
      audio.preload = "auto";
      audio.onended = () => this.complete(generation);
      audio.onerror = () => this.fail(generation, "回复语音无法解码或播放。");
      this.setState("playing");
      await audio.play();
    } catch (error) {
      if (generation === this.generation) {
        this.fail(generation, describePlaybackError(error));
      }
    }
  }

  stop(): void {
    this.generation += 1;
    const requestId = this.activeRequestId;
    this.activeRequestId = null;
    this.releaseAudio();
    this.setState("idle");
    if (requestId) {
      void invoke("cancel_tts_synthesis", { requestId }).catch(() => undefined);
    }
  }

  dispose(): void {
    this.stop();
  }

  private complete(generation: number): void {
    if (generation !== this.generation) {
      return;
    }
    this.generation += 1;
    this.releaseAudio();
    this.setState("idle");
  }

  private fail(generation: number, message: string): void {
    if (generation !== this.generation) {
      return;
    }
    this.generation += 1;
    this.activeRequestId = null;
    this.releaseAudio();
    this.setState("idle");
    this.options.onError(message);
  }

  private releaseAudio(): void {
    if (this.audio) {
      this.audio.onended = null;
      this.audio.onerror = null;
      this.audio.pause();
      this.audio.removeAttribute("src");
      this.audio.load();
      this.audio = null;
    }
    if (this.objectUrl) {
      URL.revokeObjectURL(this.objectUrl);
      this.objectUrl = null;
    }
  }

  private setState(state: TtsPlaybackState): void {
    if (state === this.state) {
      return;
    }
    this.state = state;
    this.options.onStateChange(state);
  }
}
