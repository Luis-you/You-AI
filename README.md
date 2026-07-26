# You AI

You AI 是一个 Windows 优先、本地优先的 AI 智能桌宠项目。目标是让 Live2D 角色能够进行文字和语音对话，在用户授权后理解屏幕，维护可纠正、可删除的长期记忆，并在受控工作区内协助编写代码和完成任务。

## 当前状态

项目处于 **阶段 0：风险 PoC**。`P0-001` 和 `P0-002` 已完成：Tauri 2、React、TypeScript 桌面壳可在 Windows 上开发运行和构建，当前窗口已经具备透明、无边框、置顶、拖动、鼠标穿透切换和位置恢复能力。Live2D、对话、记忆和 Provider 尚未接入。

准确进度、下一任务和阻塞项见 [`PROJECT_PROGRESS.md`](PROJECT_PROGRESS.md)。不要根据方案中的目标目录推断代码已经存在。

## 核心能力

- Live2D 桌面形象、表情、动作、视线和口型。
- 透明置顶桌宠窗口，支持拖动、最小化、关闭和鼠标穿透恢复热键。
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
```

## 文档阅读顺序

AI 或开发者开始工作前按以下顺序阅读：

1. `README.md`：项目目标和入口。
2. `PROJECT_PROGRESS.md`：当前事实、下一任务、阻塞项。
3. `YOU_AI_SOLUTION.md`：稳定架构和工程约束。
4. `docs/N_E_K_O_REFERENCE_REVIEW.md`：需要参考 N.E.K.O 时再读。

文档职责不能混用：

- 实际完成状态只写入 `PROJECT_PROGRESS.md`。
- 稳定技术决策和模块边界写入 `YOU_AI_SOLUTION.md`。
- 调研过程和外部项目分析放在 `docs/`。

## 本地资产

本机已准备三个 Live2D 模型：

| 模型 | 路径 | 用途 |
|---|---|---|
| N.E.K.O `mao_pro` | `assets/live2d/neko-mao-pro/` | P0-003 首选加载模型 |
| 玛丽偶像 4K | `assets/live2d/mari-idol-4k/` | MVP 备选模型 |
| 玛丽偶像 8K | `assets/live2d/mari-idol-8k/` | 高清备选模型 |

三个模型均已确认可以用于 You AI 的非商业开发、运行和重新分发，但禁止商业使用。模型目录当前继续由 `.gitignore` 排除，避免二进制资产误入源码提交；非商业安装包可以通过独立打包流程包含模型，并随包保留来源与非商业限制说明。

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

项目源代码许可证尚未确定。当前三个 Live2D 模型允许非商业使用和重新分发，但禁止商业使用；该限制不因项目未来采用开源许可证而改变，发布包必须明确区分源代码许可证与模型资产条款。
