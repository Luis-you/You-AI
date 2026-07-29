# Personal CosyVoice setup

This directory contains a local, personal-use CosyVoice 3 workflow.

1. Run `./install.ps1` to create the local Python 3.10 environment and install the CUDA dependencies. It downloads the required PyTorch wheel from the official CUDA 12.8 index; the old `.downloads` cache is not required.
2. Put one clean 3–10 second WAV sample in `CosyVoice/reference_audio/prompt.wav`.
3. Put its exact spoken transcript in `CosyVoice/reference_audio/prompt.txt` (UTF-8).
4. Run `./.venv/Scripts/python.exe download_model.py` once if the model is not already present.
5. Generate audio:

   ```powershell
   .\.venv\Scripts\python.exe .\generate.py --text "你好，这是本地生成的测试语音。"
   ```

The generated file is `CosyVoice/output/voice.wav`. Do not present it as an official recording or redistribute the source samples without permission.

## You AI local service

For the desktop pet, run the model once as a loopback-only GPU service instead of starting `generate.py` for every sentence:

```powershell
.\.venv\Scripts\python.exe .\serve.py
```

It loads the model once onto CUDA, listens only on `127.0.0.1:17860`, exposes `GET /health` and `POST /v1/tts`, and returns WAV in memory. Generated audio and request text are never written to this directory.
