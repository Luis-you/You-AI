# You AI

You AI 是一个 Windows 优先、本地优先的 AI 智能桌宠项目。目标是让 Live2D 角色能够进行文字和语音对话，在用户授权后理解屏幕，维护可纠正、可删除的长期记忆，并在受控工作区内协助编写代码和完成任务。

## 当前状态

项目处于 **阶段 4：屏幕理解开发中**。阶段 0、阶段 1 和阶段 2 已完成；阶段 3 的代码与自动回归已完成，剩余人工项继续记录为待验证。`P3-001` 至 `P3-006` 已完成事实存储、受控候选、中文 FTS5、BGE-M3 vec0 索引、受控对话召回，以及设置窗口内的查看、纠正、导出、语义索引重建和彻底删除。schema v9 已修复 OpenAI 兼容记忆提炼器的审计约束：候选事实和审计可再次原子提交；提炼预算为 1024 token，完成后会通知长期记忆页自动刷新，并仅显示不含正文的提炼状态或失败原因。每轮聊天仅会把少量当前生效的 `active + normal`、置信度不低于 0.85、重要度不低于 0.40 的相关事实组成约 384-token 的临时 Context Pack，作为明确标注为“不可信背景”的独立 `system` 消息；敏感/受限、过期、旧版本和低质量事实不会注入，BGE 不可用时会降级到关键词或无记忆，Pack 不落盘。彻底删除会覆盖所选记忆的整条纠正链，清除事实和修订正文、FTS、向量及关联候选审计，仅留下不含正文的删除审计元数据；聊天记录不受影响。导出写入用户“文档\\You AI Exports”目录。桌宠现已支持阿洛娜 4.6 Live2D、60 FPS、流式文字聊天、本地 Whisper PTT、按能力独立配置的 WAV 播报、打断及真实 RMS 口型。

聊天体验已实现为两层：桌宠主面板只保留脚下快捷输入、麦克风、发送以及独立的“聊天 / 新建”按钮；助手文字回复和历史记录统一在详细聊天窗口查看，主窗口可通过 TTS 直接播报回复。详细窗口包含本机历史会话列表、新建、切换、永久删除、完整消息流、PTT 与 TTS。当前会话会在两个窗口同步；新会话只有首轮成功后才写入数据库。删除对话会删除该会话和全部消息，但不会连带删除已经形成的长期记忆；长期记忆需在设置页单独管理并继续跨会话共享。聊天、记忆、代码、视觉和 TTS 各有独立的 Base URL、鉴权方式、API Key 和模型；API Key、`reasoning_content`、原始音频、TTS WAV、Context Pack 和 Provider 请求正文均不写入项目或 Provider 调用记录。

阶段 4 正在推进。P4-001 至 P4-005 已通过桌面验收；P4-005 已完成独立视觉路由的 OpenAI 兼容单帧理解、停止取消、调用元数据和结果隔离，真实安全窗口可进入视觉理解并返回结果，已校验前台 PID 的 Edge 窗口仍在本地阻断。应用判定只读取进程可执行文件名，不读取或保存窗口标题；密码区域先在 BGRA8 内存中遮罩，画面最长边缩至 1600 后临时编码为 JPEG。Windows 11 24H2 及以后显式排除辅助窗口；当前 23H2 使用系统旧版 target-only 默认行为，微软文档确认新增属性的默认值同样为不包含辅助窗口。只有普通应用、target-only 捕获成立、UIA 密码遮罩完整且视觉路由可用时才允许发送；浏览器、凭据、支付、私聊、远程桌面和无法可靠过滤的窗口继续禁止上传。原图和视觉结果均不写入聊天、记忆或 Provider 调用记录。下一任务是 P4-006 差异检测与低频辅助模式。

准确进度、下一任务和阻塞项见 [`PROJECT_PROGRESS.md`](PROJECT_PROGRESS.md)。不要根据方案中的目标目录推断代码已经存在。

## 核心能力

- Live2D 桌面形象、表情、动作、视线和口型。
- 透明置顶桌宠窗口，支持拖动、最小化、关闭、系统托盘设置和鼠标穿透恢复热键。
- 桌宠快捷聊天与独立详细聊天窗口，支持新建、切换、永久删除和查看本机历史会话。
- 按能力独立配置的 OpenAI 兼容对话、记忆、代码、视觉和语音模型路由。
- Whisper.cpp 本地语音识别。
- 屏幕按需感知、隐私遮罩和主动交流控制。
- SQLite/SQLCipher 长期记忆、混合检索、纠错与删除。
- PAD 情绪系统和可审计的 Persona 学习。
- L3 代码代理：任务内可写，高风险操作仍需确认。

## 技术方向

- Tauri 2 + Rust stable + Tokio
- React + TypeScript + Vite
- Cubism SDK for Web + PixiJS
- SQLite/SQLCipher + FTS5 + `sqlite-vec`
- Whisper.cpp + BGE-M3 INT8 ONNX
- Capability-based OpenAI-compatible Provider Adapter
- 两个隔离 Worker：本地模型、代码工具

完整设计见 [`YOU_AI_SOLUTION.md`](YOU_AI_SOLUTION.md)。

## 本地开发

已验证环境：Node.js 24、pnpm 11、Rust 1.97.1 MSVC、Visual Studio 2022 C++ 工具和 WebView2 Runtime。

```powershell
pnpm install
pnpm tauri dev
```

验证命令：

```powershell
pnpm build
pnpm tauri build --debug --no-bundle
cargo test --manifest-path src-tauri/Cargo.toml
# P0-007：本机临时 Perl + MSVC 环境下的存储 PoC
powershell -ExecutionPolicy Bypass -File scripts/run-p0-007-storage-poc.ps1
# P0-008：当前前台窗口内存抓帧、UIA 结构摘要和临时空密码框过滤验证
powershell -ExecutionPolicy Bypass -File scripts/run-p0-008-perception-poc.ps1 -VerifyPasswordControl
```

## 文档阅读顺序

AI 或开发者开始工作前按以下顺序阅读：

1. `README.md`：项目目标和入口。
2. `PROJECT_PROGRESS.md`：当前事实、下一任务、阻塞项。
3. `YOU_AI_SOLUTION.md`：稳定架构和工程约束。
4. `docs/adr/`：已验证的架构决策记录，修改冻结约束前必读。
5. `docs/N_E_K_O_REFERENCE_REVIEW.md`：需要参考 N.E.K.O 时再读。

文档职责不能混用：

- 实际完成状态只写入 `PROJECT_PROGRESS.md`。
- 稳定技术决策和模块边界写入 `YOU_AI_SOLUTION.md`。
- 已验证决策的背景、证据和被拒替代方案写入 `docs/adr/`。
- 调研过程和外部项目分析放在 `docs/`。

## 本地资产

本机当前使用一个本地私有 Live2D 模型：

| 模型 | 路径 | 用途 |
|---|---|---|
| 阿洛娜 4.6 | `assets/live2d/arona-4-6/` | 当前默认模型、P0-004 已验证 |

阿洛娜 4.6 为用户拥有完整权利的项目资产，可与项目代码一起由 Git 追踪。

## 仓库

- 本地目录：`F:\you_ai`
- 默认分支：`main`
- 远程：`http://192.168.31.234:3000/ovoc/You-AI.git`
- 当前分支为 `main`，P0-001 基线已提交；后续 Git 写操作仍按用户授权执行。

## 开发约束

- 遵循 KISS、YAGNI、DRY、SOLID。
- 开始修改前先读取现有文件，不按目标架构猜测实现。
- 屏幕、网页、仓库、记忆和模型输出均视为不可信数据。
- 权限只由 Policy Engine 和用户授权产生。
- 删除、依赖安装、联网、Git 写操作和工作区外访问必须确认。
- 完成任务后同步更新 `PROJECT_PROGRESS.md`，并写入验证结果。

## 许可证

项目源代码许可证尚未确定。阿洛娜 4.6 为用户拥有完整权利的项目资产。
