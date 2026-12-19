param(
    # 默认读应用数据目录 models/（与运行时一致，D-008）。
    [string]$BenchRoot = (Join-Path $env:LOCALAPPDATA "com.youai.desktop\data\models"),
    [int]$WhisperThreads = 8,
    [int]$BgeThreads = 8,
    [switch]$UseCuda,
    [switch]$TrackGpuMemory
)

$ErrorActionPreference = "Stop"

function ConvertTo-ProcessArguments([string[]]$Arguments) {
    return ($Arguments | ForEach-Object {
        if ($_ -match '[\s"]') {
            '"' + $_.Replace('"', '\"') + '"'
        }
        else {
            $_
        }
    }) -join ' '
}

function Get-ProcessGpuMemoryMiB([int]$ProcessId) {
    $lines = & nvidia-smi --query-compute-apps=pid,used_gpu_memory --format=csv,noheader,nounits 2>$null
    foreach ($line in $lines) {
        $parts = $line -split ','
        if ($parts.Count -ge 2 -and $parts[0].Trim() -eq $ProcessId.ToString()) {
            $value = 0
            if ([int]::TryParse($parts[1].Trim(), [ref]$value)) {
                return $value
            }
        }
    }
    return 0
}

function Invoke-MeasuredProcess([string]$FilePath, [string[]]$ArgumentList, [switch]$TrackGpuMemory) {
    $startInfo = New-Object System.Diagnostics.ProcessStartInfo
    $startInfo.FileName = $FilePath
    $startInfo.Arguments = ConvertTo-ProcessArguments $ArgumentList
    $startInfo.UseShellExecute = $false
    $startInfo.RedirectStandardOutput = $true
    $startInfo.RedirectStandardError = $true
    $startInfo.CreateNoWindow = $true

    $process = New-Object System.Diagnostics.Process
    $process.StartInfo = $startInfo
    $wallClock = [Diagnostics.Stopwatch]::StartNew()
    if (-not $process.Start()) {
        throw "Failed to start: $FilePath"
    }

    $peakWorkingSet = 0L
    $peakGpuMemory = 0
    $lastGpuSample = [DateTime]::MinValue
    while (-not $process.HasExited) {
        $process.Refresh()
        $peakWorkingSet = [Math]::Max($peakWorkingSet, $process.WorkingSet64)
        if ($TrackGpuMemory -and (([DateTime]::UtcNow - $lastGpuSample).TotalMilliseconds -ge 250)) {
            $peakGpuMemory = [Math]::Max($peakGpuMemory, (Get-ProcessGpuMemoryMiB $process.Id))
            $lastGpuSample = [DateTime]::UtcNow
        }
        Start-Sleep -Milliseconds 50
    }
    $process.WaitForExit()
    $wallClock.Stop()
    $process.Refresh()
    $peakWorkingSet = [Math]::Max($peakWorkingSet, $process.WorkingSet64)

    return [pscustomobject]@{
        exitCode = $process.ExitCode
        wallMs = [Math]::Round($wallClock.Elapsed.TotalMilliseconds, 2)
        peakWorkingSetMiB = [Math]::Round($peakWorkingSet / 1MB, 1)
        peakGpuMemoryMiB = if ($TrackGpuMemory) { $peakGpuMemory } else { $null }
        cpuMs = [Math]::Round($process.TotalProcessorTime.TotalMilliseconds, 2)
        stdout = $process.StandardOutput.ReadToEnd()
        stderr = $process.StandardError.ReadToEnd()
    }
}

function Get-WavDurationMs([string]$Path) {
    $stream = [IO.File]::OpenRead($Path)
    $reader = New-Object IO.BinaryReader($stream)
    try {
        if ([Text.Encoding]::ASCII.GetString($reader.ReadBytes(4)) -ne "RIFF") { throw "Not a RIFF WAV file: $Path" }
        $null = $reader.ReadInt32()
        if ([Text.Encoding]::ASCII.GetString($reader.ReadBytes(4)) -ne "WAVE") { throw "Not a WAVE file: $Path" }
        $byteRate = 0
        $dataBytes = 0L
        while ($reader.BaseStream.Position -lt $reader.BaseStream.Length) {
            $chunk = [Text.Encoding]::ASCII.GetString($reader.ReadBytes(4))
            $length = $reader.ReadInt32()
            $chunkStart = $reader.BaseStream.Position
            if ($chunk -eq "fmt ") {
                if ($length -lt 12) { throw "Invalid WAV format chunk: $Path" }
                $null = $reader.ReadInt16()
                $null = $reader.ReadInt16()
                $null = $reader.ReadInt32()
                $byteRate = $reader.ReadInt32()
            }
            elseif ($chunk -eq "data") {
                $dataBytes = $length
                break
            }
            $reader.BaseStream.Seek($chunkStart + $length + ($length % 2), [IO.SeekOrigin]::Begin) | Out-Null
        }
        if ($byteRate -le 0 -or $dataBytes -le 0) { throw "Missing WAV format or data chunk: $Path" }
        return [Math]::Round(($dataBytes / $byteRate) * 1000, 2)
    }
    finally {
        $reader.Dispose()
        $stream.Dispose()
    }
}

$benchRoot = [IO.Path]::GetFullPath($BenchRoot)
$whisperCli = if ($UseCuda) {
    Join-Path $benchRoot "whisper-cuda\Release\whisper-cli.exe"
}
else {
    Join-Path $benchRoot "whisper\Release\whisper-cli.exe"
}
$whisperModel = Join-Path $benchRoot "whisper\ggml-large-v3-turbo-q5_0.bin"
$jfkWav = Join-Path $benchRoot "whisper\jfk.wav"
$bgeModel = Join-Path $benchRoot "bge-m3\onnx\model_int8.onnx"
$bgeTokenizer = Join-Path $benchRoot "bge-m3\tokenizer.json"
$bgeBench = Join-Path $PSScriptRoot "bge-m3-bench.py"
$pythonDeps = Join-Path $benchRoot "python-deps"

foreach ($path in @($whisperCli, $whisperModel, $jfkWav, $bgeModel, $bgeTokenizer, $bgeBench)) {
    if (-not (Test-Path -LiteralPath $path)) { throw "Required benchmark file is missing: $path" }
}

$whisperArguments = @(
    "-m", $whisperModel,
    "-f", $jfkWav,
    "-t", $WhisperThreads,
    "-l", "en",
    "-nt",
    "-np"
)
if (-not $UseCuda) { $whisperArguments += "-ng" }
$whisper = Invoke-MeasuredProcess $whisperCli $whisperArguments -TrackGpuMemory:$TrackGpuMemory
if ($whisper.exitCode -ne 0) { throw "Whisper benchmark failed: $($whisper.stderr)" }
$transcript = (($whisper.stdout -split "`r?`n") | Where-Object { $_.Trim() } | ForEach-Object { $_.Trim() }) -join " "
if ($transcript -notmatch "fellow Americans") { throw "Whisper transcript validation failed: $transcript" }

$previousPythonPath = $env:PYTHONPATH
$env:PYTHONPATH = $pythonDeps
try {
    $bgeResults = @()
    foreach ($batchSize in @(1, 8)) {
        $result = Invoke-MeasuredProcess "python" @(
            $bgeBench,
            "--model", $bgeModel,
            "--tokenizer", $bgeTokenizer,
            "--batch-size", $batchSize,
            "--runs", 12,
            "--intra-op-threads", $BgeThreads
        )
        if ($result.exitCode -ne 0) { throw "BGE-M3 benchmark failed: $($result.stderr)" }
        $payload = $result.stdout | ConvertFrom-Json
        if ($payload.embeddingDimension -ne 1024 -or $payload.normalizedVectorNorm -ne 1) {
            throw "BGE-M3 output validation failed."
        }
        $bgeResults += [pscustomobject]@{
            batchSize = $payload.batchSize
            sequenceLength = $payload.sequenceLength
            embeddingDimension = $payload.embeddingDimension
            intraOpThreads = $payload.intraOpThreads
            sessionLoadMs = $payload.sessionLoadMs
            inferenceLatencyMs = $payload.latencyMs
            normalizedVectorNorm = $payload.normalizedVectorNorm
            processWallMs = $result.wallMs
            processPeakWorkingSetMiB = $result.peakWorkingSetMiB
            processCpuMs = $result.cpuMs
        }
    }
}
finally {
    $env:PYTHONPATH = $previousPythonPath
}

[pscustomobject]@{
    generatedAt = (Get-Date).ToString("o")
    whisper = [pscustomobject]@{
        model = "ggml-large-v3-turbo-q5_0"
        backend = if ($UseCuda) { "cuda" } else { "cpu" }
        threads = $WhisperThreads
        audioDurationMs = Get-WavDurationMs $jfkWav
        wallMs = $whisper.wallMs
        peakWorkingSetMiB = $whisper.peakWorkingSetMiB
        peakGpuMemoryMiB = $whisper.peakGpuMemoryMiB
        cpuMs = $whisper.cpuMs
        transcript = $transcript
    }
    bgeM3 = $bgeResults
} | ConvertTo-Json -Depth 6
