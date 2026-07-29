"""Generate personal-use speech with a CosyVoice reference recording."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path


ROOT = Path(__file__).resolve().parent
COSYVOICE_ROOT = ROOT / "CosyVoice"
DEFAULT_MODEL_DIR = COSYVOICE_ROOT / "pretrained_models" / "Fun-CosyVoice3-0.5B"
DEFAULT_PROMPT_WAV = COSYVOICE_ROOT / "reference_audio" / "prompt.wav"
DEFAULT_PROMPT_TEXT = COSYVOICE_ROOT / "reference_audio" / "prompt.txt"
DEFAULT_OUTPUT = COSYVOICE_ROOT / "output" / "voice.wav"


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--text", required=True, help="Text to synthesize")
    parser.add_argument("--prompt-wav", type=Path, default=DEFAULT_PROMPT_WAV)
    parser.add_argument(
        "--prompt-text",
        type=Path,
        default=DEFAULT_PROMPT_TEXT,
        help="UTF-8 transcript matching the reference audio exactly",
    )
    parser.add_argument("--model-dir", type=Path, default=DEFAULT_MODEL_DIR)
    parser.add_argument("--output", type=Path, default=DEFAULT_OUTPUT)
    parser.add_argument(
        "--cross-lingual",
        action="store_true",
        help="Generate in a different language without transferring the reference pronunciation",
    )
    return parser.parse_args()


def main() -> None:
    args = parse_args()
    for path, label in ((args.prompt_wav, "Reference audio"), (args.prompt_text, "Reference transcript")):
        if not path.is_file():
            raise FileNotFoundError(f"{label} is missing: {path}")
    if not (args.model_dir / "cosyvoice3.yaml").is_file():
        raise FileNotFoundError(
            f"CosyVoice 3 model is missing: {args.model_dir}. Run download_model.py first."
        )

    sys.path.insert(0, str(COSYVOICE_ROOT))
    sys.path.insert(0, str(COSYVOICE_ROOT / "third_party" / "Matcha-TTS"))

    import torch
    import torchaudio
    from cosyvoice.cli.cosyvoice import AutoModel

    model = AutoModel(model_dir=str(args.model_dir), fp16=torch.cuda.is_available())
    if args.cross_lingual:
        inference = model.inference_cross_lingual(args.text, str(args.prompt_wav))
    else:
        prompt_text = args.prompt_text.read_text(encoding="utf-8").strip()
        if not prompt_text:
            raise ValueError("Reference transcript is empty.")
        if "<|endofprompt|>" not in prompt_text:
            prompt_text = f"You are a helpful assistant.<|endofprompt|>{prompt_text}"
        inference = model.inference_zero_shot(args.text, prompt_text, str(args.prompt_wav))

    chunks = [item["tts_speech"] for item in inference]
    if not chunks:
        raise RuntimeError("CosyVoice returned no audio.")

    args.output.parent.mkdir(parents=True, exist_ok=True)
    torchaudio.save(str(args.output), torch.cat(chunks, dim=1), model.sample_rate)
    print(f"Generated: {args.output}")


if __name__ == "__main__":
    main()
