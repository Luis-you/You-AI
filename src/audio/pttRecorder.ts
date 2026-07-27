const TARGET_SAMPLE_RATE_HZ = 16_000;
export const MAX_PTT_DURATION_MS = 30_000;

export type PttRecording = {
  pcm: Int16Array;
  durationMs: number;
};

export class PttRecorder {
  private audioContext: AudioContext | null = null;
  private input: MediaStreamAudioSourceNode | null = null;
  private processor: ScriptProcessorNode | null = null;
  private silentOutput: GainNode | null = null;
  private stream: MediaStream | null = null;
  private chunks: Float32Array[] = [];
  private startedAt = 0;

  get isRecording() {
    return this.stream !== null;
  }

  async start(inputDeviceId: string | null) {
    if (this.isRecording) {
      return;
    }
    if (!navigator.mediaDevices?.getUserMedia) {
      throw new Error("当前运行环境不支持麦克风采集。");
    }

    const audio: MediaTrackConstraints = {
      autoGainControl: true,
      channelCount: 1,
      echoCancellation: true,
      noiseSuppression: true,
    };
    if (inputDeviceId) {
      audio.deviceId = { exact: inputDeviceId };
    }
    const stream = await navigator.mediaDevices.getUserMedia({ audio, video: false });
    const audioContext = new AudioContext();
    const input = audioContext.createMediaStreamSource(stream);
    const processor = audioContext.createScriptProcessor(4096, 1, 1);
    const silentOutput = audioContext.createGain();
    silentOutput.gain.value = 0;

    processor.onaudioprocess = (event) => {
      const channel = event.inputBuffer.getChannelData(0);
      this.chunks.push(new Float32Array(channel));
    };
    input.connect(processor);
    processor.connect(silentOutput);
    silentOutput.connect(audioContext.destination);
    await audioContext.resume();

    this.audioContext = audioContext;
    this.input = input;
    this.processor = processor;
    this.silentOutput = silentOutput;
    this.stream = stream;
    this.chunks = [];
    this.startedAt = performance.now();
  }

  async stop(): Promise<PttRecording | null> {
    if (!this.stream || !this.audioContext) {
      return null;
    }

    const audioContext = this.audioContext;
    const chunks = this.chunks;
    const durationMs = Math.round(performance.now() - this.startedAt);
    this.release();
    const pcm = downsampleToPcm16(chunks, audioContext.sampleRate);
    await audioContext.close();
    return { pcm, durationMs };
  }

  dispose() {
    const audioContext = this.audioContext;
    this.release();
    void audioContext?.close();
  }

  private release() {
    this.processor?.disconnect();
    this.input?.disconnect();
    this.silentOutput?.disconnect();
    this.stream?.getTracks().forEach((track) => track.stop());
    this.processor = null;
    this.input = null;
    this.silentOutput = null;
    this.stream = null;
    this.audioContext = null;
    this.chunks = [];
    this.startedAt = 0;
  }
}

function downsampleToPcm16(chunks: Float32Array[], inputSampleRate: number): Int16Array {
  const inputLength = chunks.reduce((total, chunk) => total + chunk.length, 0);
  if (inputLength === 0) {
    return new Int16Array();
  }
  const input = new Float32Array(inputLength);
  let offset = 0;
  for (const chunk of chunks) {
    input.set(chunk, offset);
    offset += chunk.length;
  }

  const outputLength = Math.floor((inputLength * TARGET_SAMPLE_RATE_HZ) / inputSampleRate);
  const output = new Int16Array(outputLength);
  const ratio = inputSampleRate / TARGET_SAMPLE_RATE_HZ;
  for (let index = 0; index < outputLength; index += 1) {
    const sourcePosition = index * ratio;
    const left = Math.floor(sourcePosition);
    const right = Math.min(left + 1, input.length - 1);
    const fraction = sourcePosition - left;
    const sample = input[left] * (1 - fraction) + input[right] * fraction;
    output[index] = Math.round(Math.max(-1, Math.min(1, sample)) * 32_767);
  }
  return output;
}
