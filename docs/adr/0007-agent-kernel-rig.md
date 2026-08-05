# ADR-0007：Agent 内核采用自研进程内 rig 工具循环，取代 Hermes-CN-Core 托管 Runtime

- 状态：已接受
- 日期：2026-08-05
- 来源任务：2026-08-05 内核切换（用户决策「长痛不如短痛」）

## 背景

Hermes-CN-Core 冻结版 CN Runtime（约 190 MB，含内嵌 Python 3.14、Node、TUI）作为对话与任务内核托管了会话、工具、Skills、MCP、审批和 Cron。桌面端通过 WS JSON-RPC 接入其 Gateway，并维护重连、心跳、事件看门狗与连接旋转等客户端补丁。2026-08-04 至 08-05 期间连续暴露五个黑盒可靠性问题且无收敛迹象：

1. cron 调度器选择性不启动（当前实例从未心跳），`deliver=local` 语义为「只保存不投递」，agent 工具创建的任务被静默全清（jobs.json wipe，无日志）。
2. agent 组件空闲约 30-60 秒自动关闭；事件订阅绑定连接存活期，旧连接请求照常应答但事件不再推送（回复完成却无气泡无语音、提交永久悬挂）。
3. agent 组件中途静默宕机（bootstrap 挂起 + state.db 清零，会话历史丢失）。
4. 事件通道坏死只能靠客户端逐层补丁（看门狗、提交前旋转连接）缓解，无法根治。
5. 运行时为冻结版本，升级需重打补丁脚本，黑盒行为无法审计。

## 决策

对话与任务内核改为**自研进程内 rig Agent 引擎**：

- `rig = 0.36.0`（Rust LLM 框架，MIT）锁定精确版本，工具循环/流式/工具 schema 由库提供；
- Agent 循环为 `you-ai.exe` 内 tokio 任务，无独立 runtime 子进程、无 WS、无端口、无 token；
- 传输层改为 Tauri 事件广播 + 命令直连（事件名对齐旧 ChatPanel handler）；
- 会话/消息存于本项目 SQLCipher（schema v13），定时任务落库自调度（schema v14）；
- 工具集：记忆搜索/保存（免审批）、`schedule_reminder` 定时提醒（免审批）、Tavily 搜索/提取、终端（审批+禁止清单）、文件读写（审批）；
- 审批由工具钩子暂停执行并等待 `agent_approval_respond`（300 秒超时自动拒绝）；「全部允许」模式跳过常规审批但保留硬规则；
- 人格注入：`agent-soul.md` + 行为规则 + 自定义附加指令动态组装为系统提示（preamble）；
- Hermes 全家桶移除：运行时目录、Gateway、WS 客户端、Skills 商店、MCP 管理、`you-ai-memory-mcp` 二进制、SOUL.md 注入机制、patch 脚本。

## 实测证据

- 新内核真实对话、语音、气泡、TTS、中断、审批、定时提醒、历史持久化均已通过桌面实测；
- 审批字段契约经四路审计修正（Rust camelCase → 前端 snake_case 归一化）后全链路可用；
- 记忆桥接（召回注入 + 回合后提炼）、情绪评估、主动交流、屏幕感知、用量面板在新内核下保持可用；
- Rust 120 passed / 1 ignored，`cargo check` 零错误，前端生产构建通过；
- 冷启动无任何 Hermes 进程/端口/目录残留。

## 被拒替代方案

1. **继续打补丁保留 Hermes**：事件通道坏死、调度器不启动、任务存储被清空均为黑盒行为，客户端只能缓解无法根治；三天五个不同故障且无收敛迹象。
2. **换用其它第三方 Agent 内核（Goose 等）**：同样自带记忆需再次阉割、体积不减，且集成面全新，等于换一个黑盒。
3. **纯手写工具循环（不依赖 rig）**：可行但需自研 SSE tool_calls 解析、工具 schema 生成与多轮循环；rig 提供成熟库代码，风险更低。

## 后果与剩余风险

- **收益**：体积从约 190 MB 降至单二进制内；连接管理类客户端补丁全部消失；全部行为可审计可测试；cron 自调度可控；记忆单一系统（SQLCipher），删除 MCP 桥。
- **rig 版本动荡**：0.36 明确 breaking changes 频繁；锁定精确版本，升级走独立任务 + 回归。
- **工具循环边界**：无子代理/浏览器/computer_use（原 Hermes 能力），多步复杂任务能力弱于 Hermes；当前使用模式（聊天 + 提醒 + 简单任务）不受影响。
- **opencode 网关 function calling 兼容性**：冒烟已验证；若上游协议变化需在 A0 式冒烟中先验证。
- **双窗口并发**：以单飞守卫（Rust 拒绝并发提交 + 前端流式中禁发）约束，未来如需并发需重构会话级锁。
- **构建环境**：vendored OpenSSL 需完整 Win32 Perl（Strawberry，已装并加入用户 PATH）；Git msys Perl 不可用。
