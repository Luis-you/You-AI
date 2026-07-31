# 修补 Hermes-CN 冻结运行时：补回懒加载工具索引所需的 tools/*.py 源文件。
#
# 背景：runtime 的懒工具索引（tools/registry.py build_tool_index）通过 AST 扫描
# _internal/tools/*.py 发现内置工具，但 CN 构建脚本把该目录裁剪到只剩 computer_use，
# 导致 web_search / web_extract / browser_* / vision_analyze 等工具在冻结运行时中
# 从不注册（执行器报 "Tool 'web_search' does not exist"）。本脚本把对应版本的
# tools/*.py 源文件补回 payload，扫描索引即可发现全部工具。
#
# 注意：runtime 升级会整体替换 payload 目录，升级后需对新版本重新运行本脚本。
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts/patch-hermes-runtime.ps1 [-Tag runtime-v0.19.0-cn.5]

param(
    [string]$Tag = "runtime-v0.19.0-cn.5",
    [string]$RuntimeRoot = "$env:APPDATA\com.youai.desktop\hermes-runtime"
)

$ErrorActionPreference = "Stop"

$payloadTools = Join-Path $RuntimeRoot "payload\_internal\tools"
if (-not (Test-Path $payloadTools)) {
    throw "未找到 Hermes 运行时目录：$payloadTools。请先启动一次 You AI 完成运行时安装。"
}

$work = Join-Path $env:TEMP "you-ai-hermes-patch-$Tag"
$zip = Join-Path $work "source.zip"
if (Test-Path $work) { Remove-Item $work -Recurse -Force }
New-Item -ItemType Directory -Path $work -Force | Out-Null

Write-Host "下载 $Tag 源码快照…"
$client = [System.Net.WebClient]::new()
try {
    $client.DownloadFile("https://codeload.github.com/Eynzof/Hermes-CN-Core/zip/refs/tags/$Tag", $zip)
} finally {
    $client.Dispose()
}
Expand-Archive -LiteralPath $zip -DestinationPath $work

$sourceTools = Get-ChildItem $work -Recurse -Directory -Filter "tools" |
    Where-Object { Test-Path (Join-Path $_.FullName "web_tools.py") } |
    Select-Object -First 1
if (-not $sourceTools) { throw "源码快照中未找到 tools 目录。" }

$skip = @("__init__.py", "computer_use_tool.py", "registry.py")
$copied = 0
Get-ChildItem $sourceTools.FullName -Filter "*.py" -File |
    Where-Object { $skip -notcontains $_.Name } |
    ForEach-Object {
        $target = Join-Path $payloadTools $_.Name
        if (-not (Test-Path $target)) {
            Copy-Item $_.FullName $target
            $copied++
        }
    }

Remove-Item $work -Recurse -Force
Write-Host "完成：向 $payloadTools 补入 $copied 个工具源文件。"
Write-Host "请重启 Hermes 内核（设置 → 阿洛娜的房间 → 重启内核，或重启应用）后新建会话生效。"
