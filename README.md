# You AI

You AI 是一个 Windows 优先、本地优先的 AI 智能桌宠项目。目标是让 Live2D 角色能够进行文字和语音对话，在用户授权后理解屏幕，维护可纠正、可删除的长期记忆，并在受控工作区内协助编写代码和完成任务。

## 当前状态

项目处于 **阶段 2：语音闭环开发中**。阶段 0 的 `P0-001` 至 `P0-009`、阶段 1 的 `P1-001` 至 `P1-007` 与 `P2-001`、`P2-002`、`P2-003` 已完成并通过人工验收。用户可在“阿洛娜的房间”主动开启“播放回复”，随后完整回复会经 MiMo 的 `mimo-v2.5-tts` 以预置音色“冰糖”合成为 WAV，并始终在内存中播放；默认关闭，发送新消息、按住说话或点击“停止朗读”会立即停止，迟到响应不会重新播放。透明桌宠窗口可真实渲染本地阿洛娜 4.6 Live2D 模型，当前固定 60 FPS；聊天状态会在本地切换 `thinking / speaking / idle` Cue。聊天面板已接入 `chat.stream` 的流式渲染、取消和错误提示；最近完整会话可在重启后恢复。会话上下文按约 3072 token 预算组装，且仅在模型成功返回后将用户和助手消息作为一个事务加密保存到本机。Provider 调用仅记录模型、状态、延迟、token 与失败类别，API Key、请求/回复正文、音频及 `reasoning_content` 均不落盘。Provider Base URL 与聊天、代码、视觉、TTS 路由可跨重启恢复，API Key 只存 Windows 凭据管理器；下一项为播放音频能量驱动的真实口型，长期记忆仍未接入。

准确进度、下一任务和阻塞项见 [`PROJECT_PROGRESS.md`](PROJECT_PROGRESS.md)。不要根据方案中的目标目录推断代码已经存在。

## 核心能力

- Live2D 桌面形象、表情、动作、视线和口型。
- 透明置顶桌宠窗口，支持拖动、最小化、关闭、系统托盘设置和鼠标穿透恢复热键。
- MiMo 模型族驱动的对话、视觉理解和语音合成。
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
- Capability-based MiMo Provider Adapter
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
