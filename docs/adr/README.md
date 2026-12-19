# 架构决策记录（ADR）

本目录固化 You AI 已验证的架构决策。每条 ADR 对应一项高风险依赖，记录背景、决策、实测证据、被拒替代方案和剩余风险。

规则：

- ADR 只在决策已有实测结论后写入；未验证的方向不进入本目录。
- 修改已接受的 ADR 需要新的实测证据，并遵循 `PROJECT_PROGRESS.md` 中"修改冻结约束"的要求。
- ADR 记录"为什么这样决定"；当前实现状态以 `PROJECT_PROGRESS.md` 为唯一事实源。

## 索引

| 编号 | 标题 | 状态 | 来源任务 |
|---|---|---|---|
| [ADR-0001](0001-desktop-shell-tauri.md) | 桌面外壳采用 Tauri 2 + Rust 模块化单体与透明置顶桌宠窗口 | 已接受 | P0-001、P0-002 |
| [ADR-0002](0002-live2d-cubism5-pixi.md) | Live2D 采用 Cubism Core 5 + PixiJS，参数绑定由应用侧 Manifest 完成 | 已接受（含 2026-08-24 实现修正） | P0-003、P0-004 |
| [ADR-0003](0003-mimo-capability-provider.md) | AI Provider 采用能力路由的 MiMo Adapter | 已接受（含 2026-08-24 命名修正） | P0-005 |
| [ADR-0004](0004-local-models-whisper-bge.md) | 本地模型基线：Whisper `large-v3-turbo` Q5_0 CUDA 优先，BGE-M3 INT8 ONNX CPU | 已接受 | P0-006 |
| [ADR-0005](0005-storage-sqlcipher-sqlite-vec.md) | 存储采用 SQLCipher + FTS5 + `sqlite-vec` 静态扩展 | 已接受 | P0-007 |
| [ADR-0006](0006-perception-wgc-uia.md) | 屏幕感知采用 Windows Graphics Capture + UI Automation 只读脱敏摘要 | 已接受 | P0-008 |
| [ADR-0007](0007-agent-kernel-rig.md) | Agent 内核采用自研进程内 rig 工具循环，取代 Hermes-CN-Core 托管 Runtime | 已接受 | 2026-08-05 内核切换 |
| [ADR-0008](0008-common-controls-v6-manifest.md) | Windows 链接产物在 build.rs 显式声明 Common Controls v6 manifest 依赖 | 已接受 | 2026-09-30 构建排障 |

## 模板

```markdown
# ADR-NNNN：标题

- 状态：已接受 / 已废弃（由 ADR-XXXX 取代）
- 日期：YYYY-MM-DD
- 来源任务：P0-XXX

## 背景
## 决策
## 实测证据
## 被拒替代方案
## 后果与剩余风险
```

## 尚未立 ADR 的重要决策

以下决策已在代码中生效但还没有 ADR。若要修改它们，先补 ADR 或在 `YOU_AI_SOLUTION.md` 中登记依据：

- **外部集成通道三件套**（2026-08-22 起）：Codex `app-server` 编码委派、微信 iLink 长轮询通道、Minecraft mineflayer sidecar 化身。设计稿在 `docs/upgrade-2026-08-22-hiyori-features.md`，实现按单文件模块划分（`codex.rs`、`bridge/wechat.rs`、`minecraft.rs`）。
- **PAD 情绪系统退役、表情改由模型标记驱动**（2026-08 内核切换）：`[YOU_AI_EXPRESSION]` 13 值白名单，`relationship_state` 表随之废弃（migrations v10 变空占位）。
- **终端命令解析级硬拦截**（2026-08-22 审查修复 H4）：从子串黑名单改为分段解析命令名，yolo 模式同样生效。
- **工程纪律脚本化**（`scripts/check-rust-discipline.ps1` + `lib.rs` 契约测试）：async 阻塞禁令、前端按钮守卫单一事实源、事件字段归一化强制。依据见 `docs/incident-retrospective.md`。
