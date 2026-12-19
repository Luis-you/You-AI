param(
    # 默认安装到应用数据目录 models/（与运行时 resolve_model_root 的发布形态一致，
    # D-008 后运行时不再回退仓库内 .tmp-p0-006）。
    [string]$BenchRoot = (Join-Path $env:LOCALAPPDATA "com.youai.desktop\data\models")
)

$ErrorActionPreference = "Stop"

function Get-RemoteFile([string]$Url, [string]$Destination, [long]$MinimumBytes = 1) {
    if ((Test-Path -LiteralPath $Destination) -and (Get-Item -LiteralPath $Destination).Length -ge $MinimumBytes) {
        return
    }
    $partial = "$Destination.downloading"
    $uri = [Uri]$Url
    if ($uri.Host -eq "huggingface.co") {
        $cdnUrl = (Invoke-WebRequest -Uri $Url -Method Head -MaximumRedirection 5).BaseResponse.ResponseUri.AbsoluteUri
        if (([Uri]$cdnUrl).Host -eq "huggingface.co") {
            Invoke-WebRequest -Uri $cdnUrl -OutFile $partial -TimeoutSec 30
        }
        else {
            & curl.exe --noproxy "*" --fail --location --retry 3 --continue-at - --output $partial $cdnUrl
            if ($LASTEXITCODE -ne 0) {
                throw "Download failed: $Url"
            }
        }
    }
    else {
        & curl.exe --fail --location --retry 3 --continue-at - --output $partial $Url
        if ($LASTEXITCODE -ne 0) {
            throw "Download failed: $Url"
        }
    }
    if (-not (Test-Path -LiteralPath $partial) -or (Get-Item -LiteralPath $partial).Length -lt $MinimumBytes) {
        throw "Download is incomplete: $Url"
    }
    Move-Item -LiteralPath $partial -Destination $Destination
}

$benchRoot = [IO.Path]::GetFullPath($BenchRoot)
$whisperRoot = Join-Path $benchRoot "whisper"
$bgeRoot = Join-Path $benchRoot "bge-m3"
$pythonDeps = Join-Path $benchRoot "python-deps"
New-Item -ItemType Directory -Force -Path $benchRoot, $whisperRoot, $bgeRoot, $pythonDeps | Out-Null

$whisperArchive = Join-Path $benchRoot "whisper-bin-x64.zip"
Get-RemoteFile "https://github.com/ggml-org/whisper.cpp/releases/download/v1.9.1/whisper-bin-x64.zip" $whisperArchive 5MB
$whisperCli = Get-ChildItem -LiteralPath $whisperRoot -Filter "whisper-cli.exe" -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
if ($null -eq $whisperCli) {
    Expand-Archive -LiteralPath $whisperArchive -DestinationPath $whisperRoot -Force
    $whisperCli = Get-ChildItem -LiteralPath $whisperRoot -Filter "whisper-cli.exe" -Recurse -ErrorAction Stop | Select-Object -First 1
}

Get-RemoteFile "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin" (Join-Path $whisperRoot "ggml-large-v3-turbo-q5_0.bin") 500MB
Get-RemoteFile "https://raw.githubusercontent.com/ggml-org/whisper.cpp/master/samples/jfk.wav" (Join-Path $whisperRoot "jfk.wav") 10KB

$bgeFiles = @(
    "config.json",
    "tokenizer.json",
    "special_tokens_map.json",
    "sentencepiece.bpe.model",
    "onnx/model_int8.onnx"
)
foreach ($file in $bgeFiles) {
    $destination = Join-Path $bgeRoot $file
    $parent = Split-Path -Parent $destination
    New-Item -ItemType Directory -Force -Path $parent | Out-Null
    $minimumBytes = if ($file -eq "onnx/model_int8.onnx") { 500MB } else { 1 }
    Get-RemoteFile "https://huggingface.co/Xenova/bge-m3/resolve/main/$file" $destination $minimumBytes
}

$tokenizersPackage = Join-Path $pythonDeps "tokenizers"
if (-not (Test-Path -LiteralPath $tokenizersPackage)) {
    python -m pip install --disable-pip-version-check --no-input --target $pythonDeps "tokenizers==0.22.2"
}

$files = @(
    $whisperArchive,
    $whisperCli.FullName,
    (Join-Path $whisperRoot "ggml-large-v3-turbo-q5_0.bin"),
    (Join-Path $whisperRoot "jfk.wav"),
    (Join-Path $bgeRoot "onnx\model_int8.onnx"),
    (Join-Path $bgeRoot "tokenizer.json")
) | ForEach-Object {
    $item = Get-Item -LiteralPath $_
    [pscustomobject]@{
        path = $item.FullName
        sizeMiB = [Math]::Round($item.Length / 1MB, 1)
        sha256 = (Get-FileHash -LiteralPath $item.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    }
}

[pscustomobject]@{
    benchRoot = $benchRoot
    whisperCli = $whisperCli.FullName
    files = $files
} | ConvertTo-Json -Depth 4
