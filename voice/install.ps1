param(
    [switch]$DownloadModel
)

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$python = Join-Path $root '.venv\Scripts\python.exe'

if (-not (Test-Path $python)) {
    py -3.10 -m venv (Join-Path $root '.venv')
}

& $python -m pip install --upgrade pip setuptools==80.9.0
& $python -m pip install torch==2.7.1+cu128 torchaudio==2.7.1+cu128 --index-url https://download.pytorch.org/whl/cu128

$requirements = Get-Content (Join-Path $root 'CosyVoice\requirements.txt') |
    ForEach-Object { ($_ -split '#', 2)[0].Trim() } |
    Where-Object { $_ -and $_ -notmatch '^(--|torch|torchaudio|openai-whisper)' }

& $python -m pip install @requirements
& $python -m pip install --no-build-isolation openai-whisper==20231117

if ($DownloadModel) {
    & $python (Join-Path $root 'download_model.py')
}

& $python -c "import torch, torchaudio; print(torch.__version__); print(torch.cuda.get_device_name(0)); print(torchaudio.__version__)"
