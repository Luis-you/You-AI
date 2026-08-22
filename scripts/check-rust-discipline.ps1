# You AI 开发纪律静态检查（提交/PR 前运行）
# 1. async 上下文禁止 blocking（reqwest::blocking 必须包在 spawn_blocking 内；blocking_lock/block_on 一律禁止）
# 2. 前端按钮守卫必须走 chatGuard（禁止散写 disabled={isStreaming}，删除按钮除外）
# 3. 事件 payload 读取只允许在 agentClient.ts（禁止组件直接读原始字段）

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$failures = @()

function Assert-NoMatch($path, $pattern, $allowPattern, $label) {
    $hits = Select-String -Path $path -Pattern $pattern -ErrorAction SilentlyContinue
    foreach ($hit in $hits) {
        $line = $hit.Line.Trim()
        if ($allowPattern -and $line -match $allowPattern) { continue }
        $failures += "[$label] $($hit.Path):$($hit.LineNumber) $($line.Substring(0, [Math]::Min(90, $line.Length)))"
    }
}

# 1a. blocking_lock / block_on / block_in_place：全部禁止
$rustFiles = Get-ChildItem "$root\src-tauri\src" -Filter "*.rs"
foreach ($file in $rustFiles) {
    Assert-NoMatch $file.FullName "blocking_lock|block_in_place" $null "async-blocking"
    Assert-NoMatch $file.FullName "\bblock_on\(" $null "async-blocking"
}

# 1b. reqwest::blocking：必须出现在 spawn_blocking 内（该行前 3 行内含 spawn_blocking），
#     或属于 sync 命令路径（lib.rs 白名单函数：apply_blocking_auth / fetch_provider_models）
foreach ($file in $rustFiles) {
    $lines = Get-Content $file.FullName
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -match "reqwest::blocking") {
            $context = ($lines[[Math]::Max(0, $i - 3)..$i] -join " ")
            if ($context -match "spawn_blocking") { continue }
            # 向上找最近函数名，判断是否 sync 白名单
            $fnName = ""
            for ($j = $i; $j -ge 0; $j--) {
                if ($lines[$j] -match "fn ([a-z_]+)\(") { $fnName = $Matches[1]; break }
            }
            if ($fnName -match "apply_blocking_auth|fetch_provider_models") { continue }
            $failures += "[blocking-in-async] $($file.Name):$($i + 1) reqwest::blocking 未包在 spawn_blocking 内（函数 $fnName）"
        }
    }
}

# 2. 前端守卫：disabled={isStreaming} 只允许在删除会话按钮上下文（行内含 chat-session-delete）
$tsxFiles = Get-ChildItem "$root\src\components" -Filter "*.tsx"
foreach ($file in $tsxFiles) {
    $lines = Get-Content $file.FullName
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -match "disabled=\{\s*isStreaming\s*\}") {
            $prev = if ($i -gt 0) { $lines[$i - 1] } else { "" }
            if ($prev -match "chat-session-delete") { continue }
            $failures += "[button-guard] $($file.Name):$($i + 1) 散写 disabled={isStreaming}（改用 chatGuard）"
        }
    }
}

# 3. 事件字段契约：组件中读取 Rust 原始 camelCase 字段（历史出问题的字段）
#    必须走 agentClient.normalizePayload；读映射后字段（delta/status/text/approval_id 等）放行。
$rawFieldPattern = "event\.payload\.(approvalId|toolName|toolCallId|scheduleKind|transportKind|jobName)"
foreach ($file in $tsxFiles) {
    $lines = Get-Content $file.FullName
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -match $rawFieldPattern -and $file.Name -ne "AgentSettingsDialog.tsx") {
            $failures += "[event-contract] $($file.Name):$($i + 1) 直接读原始字段（走 agentClient normalizePayload）"
        }
    }
}

if ($failures.Count -gt 0) {
    Write-Host "`n[check-rust-discipline] 发现 $($failures.Count) 个纪律问题："
    $failures | ForEach-Object { Write-Host "  - $_" }
    exit 1
}
Write-Host "[check-rust-discipline] OK：无纪律问题"
