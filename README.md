# You AI

> 角色策略：项目只保留阿洛娜 4.6 作为唯一 Live2D 形象；Agent、视觉、语音和情绪评估的独立 Provider 路由均属于阿洛娜的内部能力连接，不提供角色或形象切换。

You AI 是一个 Windows 优先、本地优先的 AI 智能桌宠项目。目标是让 Live2D 角色能够进行文字和语音对话，在用户授权后理解屏幕，维护可纠正、可删除的长期记忆，并像聊天助手一样按需协助完成任务。

## 当前状态

项目处于 **阶段 7：聊天内 Agent**（2026-08-05 已切换为自研 rig 内核，桌面验收进行中）。主聊天和任务由**进程内 Agent 引擎**（rig 0.36 工具循环）承担：设置页可管理工作目录、命令审批和 Cron 定时任务；工具集包括记忆、定时提醒、Tavily 搜索、终端与文件读写。Hermes 运行时/Gateway 已整体移除。桌宠已支持阿洛娜 4.6 Live2D、60 FPS、本地 Whisper PTT、MiMo / 本地 CosyVoice 播报、打断和真实 RMS 口型。settings schema v17 只保留 Agent 推理、视觉、TTS、情绪评估四条实际路由，外加可选的用户自定义附加指令与 Tavily Key。

聊天体验分为桌宠快捷输入和详细聊天窗口。两个窗口共享当前会话（Tauri 事件广播，无 WS 连接层），支持新建、切换、永久删除、完整消息流、PTT 与 TTS。API Key、`reasoning_content`、原始音频、TTS WAV、情绪评估原文和 Provider 请求/回复正文均不写入项目或 Provider 调用记录。

长期记忆已接入 Agent 会话：发送前按用户问题召回最多 6 条符合阈值的有效记忆并注入受控 Context Pack，成功回合后使用 Agent 推理路由异步提炼候选，同时记录候选审计与召回证据。加密存储、列表、纠正、导出、彻底删除及 FTS/BGE 索引维护继续可用；跨会话召回、纠正替换和彻底删除后的端到端桌面验收仍待执行。

阶段 4 已完成代码和单显示器阶段验收。用户在聊天中明确要求查看屏幕、当前窗口、界面或报错时，阿洛娜会先执行一次本地安全检查和视觉理解，再把摘要交给本轮对话；原图不落盘，受阻或失败时不会让 Agent 猜测。真实双屏、负坐标、混合 DPI 与更多第三方密码控件仍列为设备到位后的待验证项。阶段 5 的情绪和主动交流代码已完成，P5-007 桌面人工验收仍待执行。

阶段 6 和 P7-003b 的自制 Agent、Tool Worker、JSON/tool-calling 循环与独立代码面板已删除；Hermes 内核（含 Skills/MCP/原生记忆）于 2026-08-05 整体移除，不再作为回退路径。2026-08-05 基线为 Rust 120 passed / 1 ignored，`cargo check` 零错误，前端 TypeScript 与生产构建通过（构建需在 PATH 中提供完整 Win32 Perl，见下文本地开发）。

2026-08-01 起阶段规划调整：**阶段 8 改为「宠物智能」**（主动观察交流、观察上下文进对话、情绪进上下文、观察入口收编），原「巩固与发布」顺延为阶段 9。阶段 8 实施以阶段 7 验收关闭为前置。

准确进度、下一任务和阻塞项见 [`PROJECT_PROGRESS.md`](PROJECT_PROGRESS.md)。不要根据方案中的目标目录推断代码已经存在。

## 核心能力

- Live2D 桌面形象、表情、动作、视线和口型。
- 透明置顶桌宠窗口，支持拖动、最小化、关闭、系统托盘设置和鼠标穿透恢复热键。
- 桌宠快捷聊天与独立详细聊天窗口，支持新建、切换、永久删除和查看本机历史会话。
- 按能力独立配置的 Agent、视觉、TTS 和情绪评估模型路由。
- Whisper.cpp 本地语音识别。
- 屏幕按需 / 低频辅助感知、隐私遮罩，以及聊天中的单次视觉问答。
- SQLite/SQLCipher 长期记忆管理、索引、纠错与删除，以及跨会话召回和回合后候选提炼。
- PAD 情绪系统和可审计的 Persona 学习。
- 聊天内任务 Agent：在会话中规划与执行已启用工具（记忆/定时提醒/Tavily 搜索/终端/文件）；默认目录只提供初始上下文，不是未来能力边界。

## 技术方向

- Tauri 2 + Rust stable + Tokio
- React + TypeScript + Vite
- Cubism SDK for Web + PixiJS
- SQLite/SQLCipher + FTS5 + `sqlite-vec`
- Whisper.cpp + BGE-M3 INT8 ONNX
- Capability-based OpenAI-compatible Provider Adapter
- 自研 rig Agent 内核（进程内工具循环）、本地 Whisper Worker 和 BGE-M3 索引 Worker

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
```

> 构建前置：vendored OpenSSL 构建需要完整 Win32 Perl。机器上已安装 Strawberry Perl（`D:\SDK\perl\perl\bin`，已加入用户 PATH）；Git 自带的 msys Perl 缺少核心模块且被 OpenSSL Configure 拒绝，不能替代。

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
- 在“命令审批”下，可能改动环境的操作必须确认；“全部允许”仍不能绕过不可恢复操作的硬性禁止规则。
- 完成任务后同步更新 `PROJECT_PROGRESS.md`，并写入验证结果。

## 许可证

项目源代码许可证尚未确定。阿洛娜 4.6 为用户拥有完整权利的项目资产。
