[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [int]$ProcessId,
    [ValidateRange(1, 24)]
    [int]$DurationHours = 8,
    [ValidateRange(30, 3600)]
    [int]$SampleSeconds = 300,
    [string]$OutputPath
)

$ErrorActionPreference = "Stop"

if ([string]::IsNullOrWhiteSpace($OutputPath)) {
    $diagnosticsDirectory = Join-Path $env:LOCALAPPDATA "com.youai.desktop\diagnostics"
    New-Item -ItemType Directory -Force -Path $diagnosticsDirectory | Out-Null
    $stamp = (Get-Date).ToUniversalTime().ToString("yyyyMMddTHHmmssZ")
    $OutputPath = Join-Path $diagnosticsDirectory "p1-007-soak-$stamp.jsonl"
}

$outputDirectory = Split-Path -Parent $OutputPath
if (-not [string]::IsNullOrWhiteSpace($outputDirectory)) {
    New-Item -ItemType Directory -Force -Path $outputDirectory | Out-Null
}

function Write-Record([hashtable]$Record) {
    ($Record | ConvertTo-Json -Compress) | Add-Content -LiteralPath $OutputPath -Encoding utf8
}

$startedAt = [DateTime]::UtcNow
$deadline = $startedAt.AddHours($DurationHours)

Write-Record @{
    kind = "started"
    timestampUtc = $startedAt.ToString("O")
    processId = $ProcessId
    durationHours = $DurationHours
    sampleSeconds = $SampleSeconds
    privacy = "Process resource metrics only; no window content, chat text, API keys, or screenshots."
}

while ($true) {
    $now = [DateTime]::UtcNow
    try {
        $process = Get-Process -Id $ProcessId -ErrorAction Stop
    }
    catch {
        Write-Record @{
            kind = "exited"
            timestampUtc = $now.ToString("O")
            processId = $ProcessId
            message = "The monitored process was no longer running."
        }
        exit 1
    }

    Write-Record @{
        kind = "sample"
        timestampUtc = $now.ToString("O")
        processId = $ProcessId
        cpuSeconds = [math]::Round($process.CPU, 3)
        workingSetBytes = $process.WorkingSet64
        privateMemoryBytes = $process.PrivateMemorySize64
        pagedMemoryBytes = $process.PagedMemorySize64
        handleCount = $process.HandleCount
        threadCount = $process.Threads.Count
    }

    if ($now -ge $deadline) {
        Write-Record @{
            kind = "completed"
            timestampUtc = [DateTime]::UtcNow.ToString("O")
            processId = $ProcessId
            elapsedSeconds = [math]::Round(([DateTime]::UtcNow - $startedAt).TotalSeconds, 3)
        }
        exit 0
    }

    $remainingSeconds = [math]::Ceiling(($deadline - $now).TotalSeconds)
    Start-Sleep -Seconds ([math]::Min($SampleSeconds, $remainingSeconds))
}
