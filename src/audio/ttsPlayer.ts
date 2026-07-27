import { invoke } from "@tauri-apps/api/core";

export type TtsPlaybackState = "idle" | "synthesizing" | "playing";

type TtsSynthesis = {
  requestId: string;
  audioBase64: string;
  latencyMs: number;
};

type TtsPlayerOptions = {
  onStateChange: (state: TtsPlaybackState) => void;
  onSpeechLevelChange: (level: number | null) => void;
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
  private audioContext: AudioContext | null = null;
  private audioSource: MediaElementAudioSourceNode | null = null;
  private analyser: AnalyserNode | null = null;
  private analyserSamples: Float32Array<ArrayBuffer> | null = null;
  private analysisFrame: number | null = null;
  private speechEnvelope = 0;
  private lastSpeechLevel = 0;
  private lastSpeechLevelAt = 0;
  private speechLevelActive = false;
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
      await this.connectAudioAnalysis(audio);
      this.setState("playing");
      await audio.play();
      if (generation === this.generation) {
        this.startAudioAnalysis(generation);
      }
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
    this.releaseAudioAnalysis();
    if (this.objectUrl) {
      URL.revokeObjectURL(this.objectUrl);
      this.objectUrl = null;
    }
  }

  private async connectAudioAnalysis(audio: HTMLAudioElement): Promise<void> {
    if (typeof AudioContext === "undefined") {
      return;
    }

    const context = new AudioContext();
    const source = context.createMediaElementSource(audio);
    const analyser = context.createAnalyser();
    analyser.fftSize = 256;
    analyser.smoothingTimeConstant = 0.35;
    source.connect(analyser);
    analyser.connect(context.destination);
    this.audioContext = context;
    this.audioSource = source;
    this.analyser = analyser;
    this.analyserSamples = new Float32Array(analyser.fftSize);
    this.speechEnvelope = 0;
    this.lastSpeechLevel = 0;
    this.lastSpeechLevelAt = 0;
    this.speechLevelActive = true;
    this.options.onSpeechLevelChange(0);
    if (context.state === "suspended") {
      await context.resume();
    }
  }

  private startAudioAnalysis(generation: number): void {
    const sample = (timestamp: number) => {
      if (
        generation !== this.generation ||
        !this.analyser ||
        !this.analyserSamples
      ) {
        return;
      }

      this.analyser.getFloatTimeDomainData(this.analyserSamples);
      let energy = 0;
      for (const value of this.analyserSamples) {
        energy += value * value;
      }
      const rms = Math.sqrt(energy / this.analyserSamples.length);
      const target = Math.min(1, Math.max(0, rms - 0.018) * 6.5);
      const smoothing = target > this.speechEnvelope ? 0.55 : 0.2;
      this.speechEnvelope += (target - this.speechEnvelope) * smoothing;
      const level = Math.min(1, Math.pow(this.speechEnvelope, 0.72));
      if (
        timestamp - this.lastSpeechLevelAt >= 33 &&
        (Math.abs(level - this.lastSpeechLevel) >= 0.015 ||
          timestamp - this.lastSpeechLevelAt >= 100)
      ) {
        this.lastSpeechLevel = level;
        this.lastSpeechLevelAt = timestamp;
        this.options.onSpeechLevelChange(level);
      }
      this.analysisFrame = window.requestAnimationFrame(sample);
    };
    this.analysisFrame = window.requestAnimationFrame(sample);
  }

  private releaseAudioAnalysis(): void {
    if (this.analysisFrame !== null) {
      window.cancelAnimationFrame(this.analysisFrame);
      this.analysisFrame = null;
    }
    this.audioSource?.disconnect();
    this.analyser?.disconnect();
    if (this.audioContext) {
      void this.audioContext.close().catch(() => undefined);
    }
    this.audioContext = null;
    this.audioSource = null;
    this.analyser = null;
    this.analyserSamples = null;
    this.speechEnvelope = 0;
    if (this.speechLevelActive) {
      this.speechLevelActive = false;
      this.options.onSpeechLevelChange(null);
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
