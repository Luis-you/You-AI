# ADR-0006：屏幕感知采用 Windows Graphics Capture + UI Automation 只读脱敏摘要

- 状态：已接受
- 日期：2026-07-26
- 最后修订：2026-07-27
- 来源任务：P0-008、P4-005

## 背景

阶段 4 的屏幕理解需要单窗口/显示器画面捕获和界面结构摘要，同时受最小披露原则约束：密码等敏感内容绝不进入上传链路，原始截图默认不落盘。多显示器与 DPI 缩放要求坐标语义明确。

## 决策

- 画面捕获采用 Windows Graphics Capture（`windows-capture 2.0.0`），结构读取采用 Windows UI Automation。
- 进程在任何 user32 查询前请求每显示器 DPI 感知（per-monitor DPI awareness），显示器矩形、窗口边界与捕获帧统一使用物理像素语义。
- 原始帧仅在回调内存缓冲中读取后释放：不写盘、不输出像素、不联网。
- UIA 只读取 `IsPassword`，以及非密码节点的控件类型和边界；不得读取 `Name`、`Value`、`HelpText`、`AutomationId` 等可能含用户内容的属性。密码节点只计数并跳过后续读取，输出仅为计数和 `password_controls_redacted=true`。
- WGC 排除光标和边框。Windows 11 24H2 及以后显式设置 `IncludeSecondaryWindows=false`；旧系统没有该属性，沿用 target-only 默认捕获并视为辅助窗口已排除。只有无法保证 target-only 语义、应用分类、密码遮罩或视觉路由任一检查失败时，才允许 `secondary_windows_excluded=false` 并禁止上传。
- PoC 以 Cargo example 形式存在，不参与正式 `you-ai` 打包。

## 实测证据

`scripts/run-p0-008-perception-poc.ps1 -VerifyPasswordControl` 通过，另有 2 个纯单元测试：

- 实际前台窗口捕获 2560×1528 BGRA8 内存帧；窗口 DPI 144，显示器物理矩形 `0,0,2560,1600`。
- 临时空 Windows 密码框捕获 542×216 内存帧，UIA 识别 1 个真实密码控件并报告已脱敏。
- 截图只在内存缓冲中统计尺寸、字节数和非零字节数。
- `pnpm build`、`cargo build --locked --bins`、`pnpm tauri build --debug --no-bundle` 均通过，PoC 不影响正式产物。
- Microsoft Learn 说明 [`GraphicsCaptureSession.IncludeSecondaryWindows`](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession.includesecondarywindows) 从 Windows 11 24H2（10.0.26100）引入且默认值为 `false`；本机 23H2（22631）因此使用等价的旧版 target-only 默认行为。
- P4-005 在本机完成真实 Provider 验收：安全窗口通过本地评估并返回视觉结果，在途请求可取消；已校验前台 PID 的 Edge 窗口被判为不可验证应用，未进入 Provider。

## 被拒替代方案

- **BitBlt/GDI 截屏**：旧 API，对硬件加速窗口、受保护内容和混合 DPI 的行为不可靠，且无系统级捕获指示。
- **UIA 全文读取 + OCR 兜底**：读取 `Name`/`Value` 会把用户内容（含密码框外的敏感文本）引入进程，违反最小披露；结构摘要 + 按需单帧已满足设计。
- **持续录屏/后台高频采样**：明确列入首版不做；即使专注任务模式也只发送必要单帧。

## 后果与剩余风险

- 当前机器只枚举到一块物理显示器：第二显示器（负坐标、不同 DPI）的真实抓帧与坐标验收保留为后续验证项（V-001），不能由单元测试替代；连接第二显示器后重跑同一 PoC 脚本验收。
- 当前系统运行在旧版 target-only 路径；升级到 24H2 及以后时必须继续显式设置 `IncludeSecondaryWindows=false`，不能依赖系统默认值。
- P4-004 已补齐浏览器、凭据、支付、私聊和远程桌面的本地阻断及密码区域内存遮罩；更多第三方密码控件仍需阶段验收。
- 屏幕上传只由 P4-005 的用户主动按需观察授权，且必须消费本 ADR 的捕获语义和 P4-004 的全部本地安全结果；本 ADR 本身不授权后台或持续捕获。
