"""Download the recommended CosyVoice 3 model into this project."""

from pathlib import Path

from modelscope import snapshot_download


ROOT = Path(__file__).resolve().parent
TARGET = ROOT / "CosyVoice" / "pretrained_models" / "Fun-CosyVoice3-0.5B"

snapshot_download("FunAudioLLM/Fun-CosyVoice3-0.5B-2512", local_dir=str(TARGET))
print(f"Model downloaded to: {TARGET}")
