"""Local, GPU-first CosyVoice service for You AI.

The service only listens on loopback and never writes generated audio to disk.
"""

from __future__ import annotations

import argparse
import io
import json
import sys
import threading
import time
import wave
from collections import OrderedDict
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any


ROOT = Path(__file__).resolve().parent
COSYVOICE_ROOT = ROOT / "CosyVoice"
DEFAULT_MODEL_DIR = COSYVOICE_ROOT / "pretrained_models" / "Fun-CosyVoice3-0.5B"
DEFAULT_PROMPT_WAV = COSYVOICE_ROOT / "reference_audio" / "prompt.wav"
DEFAULT_PROMPT_TEXT = COSYVOICE_ROOT / "reference_audio" / "prompt.txt"
MAX_BODY_BYTES = 128 * 1024
MAX_TEXT_CHARS = 6_000
SPEAKER_ID = "you-ai-arona"
MAX_CACHED_UTTERANCES = 12
MAX_CACHEABLE_TEXT_CHARS = 48


class CosyVoiceService:
    def __init__(self, model_dir: Path, prompt_wav: Path, prompt_text: Path) -> None:
        self._model_dir = model_dir
        self._prompt_wav = prompt_wav
        self._prompt_text_path = prompt_text
        self._model: Any = None
        self._sample_rate = 0
        self._device = "unknown"
        self._lock = threading.Lock()
        self._audio_cache: OrderedDict[str, bytes] = OrderedDict()

    def load(self) -> None:
        for path, label in (
            (self._model_dir / "cosyvoice3.yaml", "CosyVoice 3 model"),
            (self._prompt_wav, "Reference audio"),
            (self._prompt_text_path, "Reference transcript"),
        ):
            if not path.is_file():
                raise FileNotFoundError(f"{label} is missing: {path}")

        sys.path.insert(0, str(COSYVOICE_ROOT))
        sys.path.insert(0, str(COSYVOICE_ROOT / "third_party" / "Matcha-TTS"))
        import torch
        from cosyvoice.cli.cosyvoice import AutoModel

        if not torch.cuda.is_available():
            raise RuntimeError("CUDA is unavailable; the local You AI voice service requires an NVIDIA GPU.")
        self._model = AutoModel(model_dir=str(self._model_dir), fp16=True)
        self._sample_rate = self._model.sample_rate
        self._device = torch.cuda.get_device_name(0)
        prompt_text = self._prompt_text_path.read_text(encoding="utf-8").strip()
        if not prompt_text:
            raise ValueError("Reference transcript is empty.")
        if "<|endofprompt|>" not in prompt_text:
            prompt_text = f"You are a helpful assistant.<|endofprompt|>{prompt_text}"
        self._cache_speaker(prompt_text)
        self._warm_up()

    def health(self) -> dict[str, Any]:
        return {
            "ready": self._model is not None,
            "engine": "cosyvoice3",
            "device": self._device,
            "sampleRate": self._sample_rate,
        }

    def synthesize(self, text: str) -> tuple[bytes, int]:
        if self._model is None:
            raise RuntimeError("CosyVoice model is not ready.")

        started = time.perf_counter()
        pcm = self._cached_pcm(text)
        if pcm is None:
            with self._lock:
                pcm = self._cached_pcm(text)
                if pcm is None:
                    pcm = b"".join(self._generate_pcm(text))
                    if not pcm:
                        raise RuntimeError("CosyVoice returned no audio.")
                    self._remember_pcm(text, pcm)
        wav = io.BytesIO()
        with wave.open(wav, "wb") as output:
            output.setnchannels(1)
            output.setsampwidth(2)
            output.setframerate(self._sample_rate)
            output.writeframes(pcm)
        return wav.getvalue(), int((time.perf_counter() - started) * 1_000)

    def _generate_pcm(self, text: str):
        assert self._model is not None
        for item in self._model.inference_zero_shot(
            text,
            "",
            str(self._prompt_wav),
            zero_shot_spk_id=SPEAKER_ID,
            stream=False,
        ):
            yield self._to_pcm16(item["tts_speech"])

    def _cache_speaker(self, prompt_text: str) -> None:
        assert self._model is not None
        model_input = self._model.frontend.frontend_zero_shot(
            "", prompt_text, str(self._prompt_wav), self._sample_rate, ""
        )
        del model_input["text"]
        del model_input["text_len"]
        self._model.frontend.spk2info[SPEAKER_ID] = model_input

    def _warm_up(self) -> None:
        for _ in self._generate_pcm("嗯。"):
            break

    @staticmethod
    def _to_pcm16(speech: Any) -> bytes:
        import torch

        return (
            (speech.squeeze(0).clamp(-1, 1) * 32_767)
            .to(torch.int16)
            .cpu()
            .numpy()
            .tobytes()
        )

    def _cached_pcm(self, text: str) -> bytes | None:
        if len(text) > MAX_CACHEABLE_TEXT_CHARS:
            return None
        cached = self._audio_cache.get(text)
        if cached is not None:
            self._audio_cache.move_to_end(text)
        return cached

    def _remember_pcm(self, text: str, pcm: bytes) -> None:
        if len(text) > MAX_CACHEABLE_TEXT_CHARS:
            return
        self._audio_cache[text] = pcm
        self._audio_cache.move_to_end(text)
        while len(self._audio_cache) > MAX_CACHED_UTTERANCES:
            self._audio_cache.popitem(last=False)


class RequestHandler(BaseHTTPRequestHandler):
    service: CosyVoiceService

    def log_message(self, _format: str, *_args: object) -> None:
        # Request bodies can contain private chat text, so never log them.
        return

    def do_GET(self) -> None:  # noqa: N802
        if self.path != "/health":
            self.send_error(HTTPStatus.NOT_FOUND)
            return
        self._write_json(HTTPStatus.OK, self.service.health())

    def do_POST(self) -> None:  # noqa: N802
        if self.path != "/v1/tts":
            self.send_error(HTTPStatus.NOT_FOUND)
            return
        try:
            content_length = int(self.headers.get("Content-Length", "0"))
            if content_length <= 0 or content_length > MAX_BODY_BYTES:
                raise ValueError("Invalid request body size.")
            payload = json.loads(self.rfile.read(content_length))
            text = payload.get("text") if isinstance(payload, dict) else None
            if not isinstance(text, str) or not text.strip():
                raise ValueError("Text is required.")
            if len(text) > MAX_TEXT_CHARS:
                raise ValueError(f"Text exceeds {MAX_TEXT_CHARS} characters.")
            audio, latency_ms = self.service.synthesize(text.strip())
        except ValueError as error:
            self._write_json(HTTPStatus.BAD_REQUEST, {"error": str(error)})
            return
        except Exception as error:  # Keep local implementation details out of the client.
            self._write_json(HTTPStatus.SERVICE_UNAVAILABLE, {"error": "Local CosyVoice synthesis failed."})
            print(f"CosyVoice request failed: {error}", file=sys.stderr)
            return

        self.send_response(HTTPStatus.OK)
        self.send_header("Content-Type", "audio/wav")
        self.send_header("Content-Length", str(len(audio)))
        self.send_header("X-You-Ai-Latency-Ms", str(latency_ms))
        self.end_headers()
        self.wfile.write(audio)

    def _write_json(self, status: HTTPStatus, payload: dict[str, Any]) -> None:
        body = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=17860)
    parser.add_argument("--model-dir", type=Path, default=DEFAULT_MODEL_DIR)
    parser.add_argument("--prompt-wav", type=Path, default=DEFAULT_PROMPT_WAV)
    parser.add_argument("--prompt-text", type=Path, default=DEFAULT_PROMPT_TEXT)
    return parser.parse_args()


def main() -> None:
    args = parse_args()
    service = CosyVoiceService(args.model_dir, args.prompt_wav, args.prompt_text)
    service.load()
    RequestHandler.service = service
    server = ThreadingHTTPServer((args.host, args.port), RequestHandler)
    print(f"You AI CosyVoice ready on http://{args.host}:{args.port} ({service.health()['device']})")
    server.serve_forever()


if __name__ == "__main__":
    main()
