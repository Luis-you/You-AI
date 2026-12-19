# You AI

> 角色策略：项目只保留阿洛娜 4.6 作为唯一 Live2D 形象；Agent、视觉、语音和会话命名的独立 Provider 路由均属于阿洛娜的内部能力连接，不提供角色或形象切换。

You AI 是一个 Windows 优先、本地优先的 AI 智能桌宠项目。目标是让 Live2D 角色能够进行文字和语音对话，在用户授权后理解屏幕，维护可纠正、可删除的长期记忆，并像聊天助手一样按需协助完成任务。

## 当前状态

> 最后更新：2026-08-24。准确进度、下一任务和阻塞项见 [`PROJECT_PROGRESS.md`](PROJECT_PROGRESS.md)；不要根据方案中的目标目录推断代码已经存在。

项目处于 **阶段 8「宠物智能」代码完成 + 外部集成扩展（Codex / 微信 / Minecraft）实测阶段**。

- **Agent 内核**：主聊天与任务由进程内 rig 0.36 工具循环承担（`agent.rs` + `agent_tools.rs`），无 WS/子进程 runtime，事件经 Tauri 广播。Hermes 运行时/Gateway 已于 2026-08-05 整体移除（`src/hermes/` 目录名与 `build_hermes_memory_context` 等属历史命名残留）。
- **工具集**：记忆搜索/保存、定时提醒、Tavily 搜索/提取、网页抓取、终端（审批 + 命令解析级高危硬拦截）、文件读写（审批 + 默认目录沙箱）、子代理委派、Skills（技能即工具）、MCP 服务器工具，以及三项外部集成工具 `coding_agent`/`codex_projects`（Codex 委派）、`minecraft_companion`（游戏化身）。
- **外部集成**：Codex `app-server` 编码委派（异步结果经 `coding-agent-result` 唤醒）、微信 iLink 长轮询通道（扫码登录、owner 配对、分片发送）、Minecraft 化身（Node mineflayer sidecar，27 个动作，含建造/熔炼/睡觉/钓鱼/探索）。
- **桌宠与语音**：阿洛娜 4.6 Live2D、模型标记驱动表情（`[YOU_AI_EXPRESSION]` 13 值白名单）、本地 Whisper PTT、MiMo 云端或本地 CosyVoice 播报、打断与真实 RMS 口型。
- **数据与配置**：SQLCipher 数据库 schema **v16**（DPAPI 包装随机 key）；settings schema **v16** 保留 Agent 推理（code）、视觉、TTS、会话命名四条路由；全部 API Key 存 Windows 凭据管理器，微信 token 存 keyring，settings.json 绝不含密钥。
- **回归基线（2026-08-24）**：Rust `cargo test --lib` 140 passed / 0 failed / 1 ignored（BGE 资产 smoke 按设计忽略）；`scripts/check-rust-discipline.ps1` 零问题；`pnpm build` 通过；`node --check src-tauri/sidecar/minecraft/worker.js` 通过。

长期记忆已接入 Agent 会话：发送前按用户问题召回最多 6 条符合阈值（sensitivity=normal、confidence≥0.85、importance≥0.40）的有效记忆并注入 `[YOU_AI_MEMORY_CONTEXT]` 信封，成功回合后用 Agent 推理路由异步提炼候选并记录审计与召回证据；模型也可经 `memory_search`/`memory_save` 工具主动读写（免审批、带审计）。

屏幕理解已完成代码与单显示器阶段验收：聊天中明确要求查看屏幕、窗口、界面或报错时，先做本地安全检查与单帧视觉理解，再把受控摘要交给本轮对话；原图不落盘，受阻或失败时不让 Agent 猜测。真实双屏、负坐标、混合 DPI 与更多第三方密码控件仍为设备到位后的待验证项。阶段 5 的 PAD 情绪系统与独立关系状态已随「模型标记驱动表情」架构移除，主动交流治理由 P8-001 观察链路继承。

## 核心能力

- Live2D 桌面形象、表情、动作、视线和口型；透明置顶窗口、拖动、托盘设置、鼠标穿透恢复热键（`Ctrl+Shift+Y`）。
- 三窗口结构：桌宠主窗（快捷输入 + Live2D + 任务状态浮层）、独立详细聊天窗、独立设置窗；当前会话经 Tauri 事件跨窗口同步。
- 按能力独立配置的 Agent 推理、视觉、TTS、会话命名四条模型路由（OpenAI 兼容）。
- 本地 Whisper PTT 语音输入 + MiMo / 本地 CosyVoice 语音播报与真实 RMS 口型。
- 屏幕按需 / 低频辅助感知、隐私遮罩与敏感场景本地阻断，以及聊天中的单次视觉问答。
- SQLCipher 长期记忆：跨会话召回、回合后候选提炼、纠正（supersede）、导出、整链彻底删除、FTS5 + BGE-M3 双索引维护。
- 聊天内任务 Agent：工作目录、命令审批模式、Skills、MCP 服务器、Cron 定时任务均可在会话设置中管理。
- 外部集成：Codex 编码委派、微信 iLink 远程对话、Minecraft 游戏化身（可在游戏内指挥采集/合成/战斗/建造）。

## 技术方向

- Tauri 2 + Rust stable + Tokio
- React 19 + TypeScript + Vite 7
- Cubism Core 5 + PixiJS 6（`pixi-live2d-display`）
- SQLite/SQLCipher + FTS5 + `sqlite-vec`
- Whisper.cpp + BGE-M3 INT8 ONNX（隔离 Worker 进程）
- Capability-based OpenAI-compatible Provider Adapter
- 自研 rig 0.36 Agent 内核（进程内工具循环）+ Node mineflayer sidecar（Minecraft）

完整设计见 [`YOU_AI_SOLUTION.md`](YOU_AI_SOLUTION.md)。

## 本地开发

已验证环境：Node.js 24、pnpm 11、Rust 1.97.1 MSVC、Visual Studio 2022 C++ 工具和 WebView2 Runtime。Minecraft 化身另需 Node.js 14+（sidecar 依赖 `src-tauri/sidecar/minecraft/` 下 `npm install`）。

```powershell
pnpm install
pnpm tauri dev
```

验证命令（按风险相称选择，改 Rust 必跑前两条）：

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --lib   # 当前基线 140 passed / 1 ignored
powershell -ExecutionPolicy Bypass -File scripts/check-rust-discipline.ps1
pnpm build
node --check src-tauri/sidecar/minecraft/worker.js       # 改 Minecraft sidecar 时
pnpm tauri build --debug --no-bundle
```

> 构建前置：vendored OpenSSL 构建需要完整 Win32 Perl。机器上已安装 Strawberry Perl（`D:\SDK\perl\perl\bin`，已加入用户 PATH）；Git 自带的 msys Perl 缺少核心模块且被 OpenSSL Configure 拒绝，不能替代。

运行时路径（排障时按此找文件，注意两个 AppData 根不同）：

| 用途 | 路径 |
|---|---|
| 数据库与设置 | `%LOCALAPPDATA%\com.youai.desktop\data\`（`you-ai.db`、`you-ai.key.dpapi`、`settings.json`） |
| 诊断日志 | `%APPDATA%\com.youai.desktop\memory-extraction.log`（含 `[panic]`/`[tool]`/`[minecraft]`/`[skill]` 前缀，512 KiB 轮转） |
| 记忆导出 | `文档\You AI Exports\` |
| 本地 CosyVoice | `voice\serve.py`，仅监听 `127.0.0.1:17860` |

## 文档阅读顺序

AI 或开发者开始工作前按以下顺序阅读：

1. `README.md`：项目目标、当前能力全貌和入口。
2. `PROJECT_PROGRESS.md`：当前事实、已知缺陷、下一任务、阻塞项。
3. `YOU_AI_SOLUTION.md`：稳定架构、模块边界和工程约束。
4. `docs/adr/`：已验证的架构决策记录，修改冻结约束前必读。
5. `docs/incident-retrospective.md`：内核切换期故障复盘，解释了纪律脚本与契约约束的来由。
6. `docs/review-2026-08-22.md`：历史全项目审查基线（其问题清单已大部分修复，不代表当前状态）。
7. `docs/upgrade-2026-08-22-hiyori-features.md`：Codex / 微信 / Minecraft 三项集成的设计稿（已落地，实现按单文件模块划分）。
8. `docs/N_E_K_O_REFERENCE_REVIEW.md`：需要参考 N.E.K.O 时再读。

文档职责不能混用：

- 实际完成状态、已知缺陷和验证基线只写入 `PROJECT_PROGRESS.md`。
- 稳定技术决策、模块边界和运行时契约写入 `YOU_AI_SOLUTION.md`。
- 已验证决策的背景、证据和被拒替代方案写入 `docs/adr/`。
- 调研过程、外部项目分析和一次性审查报告放在 `docs/`。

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
- 最新提交：`048d437 feat(integration)`（Codex / 微信 / Minecraft 三项集成）。此后的 Minecraft 升级批次（MC-002~MC-006）与本轮文档更新尚未提交；Git 写操作仍按用户授权执行。

## 开发约束

- 遵循 KISS、YAGNI、DRY、SOLID。
- 开始修改前先读取现有文件，不按目标架构猜测实现。
- 屏幕、网页、仓库、记忆、模型输出、Codex 结果、微信消息和 Minecraft 玩家聊天均视为不可信数据。
- 权限只由审批门和用户授权产生；数据内容本身永不产生授权。
- 在「命令审批」下，可能改动环境的操作必须确认；「全部允许」（yolo）仍不能绕过终端命令解析级的不可恢复操作硬拦截。
- 异步模块（`agent.rs`/`agent_tools.rs`/`mcp.rs`/`cron_delivery.rs`）禁止 `blocking_lock`/`block_in_place`/`block_on`；阻塞 IO 必须走 `spawn_blocking`。由 `scripts/check-rust-discipline.ps1` 与 `lib.rs` 契约测试双重把关。
- 前端不得散写 `disabled={isStreaming}`（统一走 `src/components/chatGuard.ts`），也不得直接读事件的 camelCase 字段（统一走 `agentClient.normalizePayload`）。
- 完成任务后同步更新 `PROJECT_PROGRESS.md`，并写入变更文件、验证命令与剩余风险。

## 许可证

项目源代码许可证尚未确定。阿洛娜 4.6 为用户拥有完整权利的项目资产。
