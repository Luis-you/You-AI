# Agent 内核切换：Hermes → rig 实施计划

> **状态：已实施（2026-08-05）。** A0-A5 全部完成：rig 依赖与冒烟、storage v13/v14 会话与 cron 落库、agent.rs/agent_tools.rs 内核与六工具、Tauri 事件+命令传输层、前端 agentClient 迁移、Hermes 全家桶删除。桌面验收进行中（详见 PROJECT_PROGRESS.md 2026-08-05 变更记录与 ADR-0007）。本计划保留为决策与过程档案。

## 背景与目标

Hermes 运行时（冻结版 CN 内核）近三天暴露 5 个黑盒可靠性问题且无收敛迹象：

1. cron 调度器选择性不启动（当前实例从未心跳），任务只存不投（`deliver=local`）
2. agent 工具创建的任务被静默全清（jobs.json wipe，无日志）
3. **agent 空闲 ~30-60s 自动关闭，事件订阅绑定连接存活期**——旧连接请求通、事件不通，回复完成却无气泡无语音（今日核心问题，已用旋转连接兜底）
4. agent 组件中途静默宕机（20:57:56，bootstrap 挂起 + state.db 清零）
5. 会话历史被清空（20:57:57）

结论：核心可靠性故障均源于 Hermes 黑盒行为，客户端只能逐层打补丁。用户决策：**切换为 rig（0xPlaygrounds/rig，Rust LLM agent 框架，MIT，0.36.0）**——进程内 Rust 库，工具循环/流式/工具 schema 由库提供，架构与"自研轻量内核"方案一致但更省。

## 架构决策（已定）

| 决策点 | 选择 | 理由 |
|---|---|---|
| 部署形态 | 进程内 tokio（rig 库直嵌 you-ai.exe） | 无子进程/端口/token/代理；工具执行本身是子进程 |
| 传输层 | **Tauri 事件 + 命令**（弃 WS） | 近三天 80% 痛苦源于 WS 连接管理（重连/心跳/看门狗/旋转/订阅坏死），事件+命令全部消除 |
| 会话存储 | storage v17 自有 `conversations`/`messages` 表 | rig 不管理会话；复用现有 SQLCipher |
| 辅助调用 | 情绪/主动/记忆提炼/播报精炼/TTS/视觉**保持现有 OpenAiChatAdapter 不动** | 这些不经过 Hermes，改动面最小 |
| 人格注入 | rig preamble = SOUL + 自定义指令 + 记忆信封 | 替换 SOUL.md 受管区块机制 |
| 记忆工具 | 进程内直调 storage（删 you-ai-memory-mcp 二进制） | 消除双记忆与 MCP 桥 |
| 版本策略 | 锁 `=0.36.0`，升级独立任务 | rig 明确 breaking changes 频繁，主动权在我们 |

## 耦合面清单（替换边界）

### 要删除（Hermes 专属）
- `src-tauri/src/hermes_runtime.rs`（536 行：下载/校验/解压/config/SOUL 注入/启动/健康/代理）
- `src-tauri/src/bin/you_ai_memory_mcp.rs` + Cargo.toml bin 条目
- `scripts/` 下 patch-hermes-runtime 类脚本
- `hermes-runtime/` 目录（~190MB，AppData 下）
- lib.rs 命令：`get_hermes_runtime_status`、`get_hermes_gateway_config`、`hermes_dashboard_request`、`restart_hermes_runtime`、`select_active_hermes_conversation`（改语义）、`build_hermes_memory_context`（改签名，去 hermes_session_id）
- 前端 `src/hermes/gateway.ts`（WS 客户端）、`src/hermes/dashboard.ts`（sessions/skills/mcp/cron 的 REST 代理）
- lib.rs setup 中 `start_background`、`kill_stale_runtime_listener`、运行时状态机

### 要保留（不动或微调）
- `provider/` 全套（chat/vision/tts/sse）——辅助调用继续用
- `storage/` 全套 + `memory_bridge.rs`（去 hermes 参数名即可）
- `emotion.rs`/`emotion_appraisal.rs`/`relationship.rs`/`proactive.rs`/`perception.rs`/`local_model.rs`/`local_tts_runtime.rs`
- `cron_delivery.rs`（桌面端自投递，prompt 即提醒文案，不依赖 agent 执行）
- 前端 ChatPanel（事件 handler 复用）/App 气泡/TTS/PTT/任务面板/设置页（cron UI 改为直连新命令或保留 dashboard 风格前端）

### 新增
- `src-tauri/src/agent.rs`：rig 封装（见 A2）
- `src-tauri/src/agent_tools.rs`：工具定义（终端/搜索/记忆/文件）
- `src-tauri/src/storage/conversation.rs`：会话/消息 CRUD
- 前端 `src/hermes/agentClient.ts`：事件订阅 + 命令调用（替代 gateway.ts）

## 分阶段实施

### A0：依赖与冒烟（半天）
1. Cargo.toml：`rig = { version = "=0.36.0", features = ["openai"] }`；tokio 补 `rt-multi-thread, macros, process`（process 供终端工具）
2. cargo check 编译通过（首次拉取 rig 及依赖）
3. 冒烟（并入此阶段，不等 A3）：临时 example 或测试——`openai::Client::from_url("https://opencode.ai/zen/go/v1", key)` 跑通：a) 无工具单轮 `prompt()`；b) 一个 `#[derive(Tool)]` 工具被模型调用。**验证 opencode 网关 function calling 兼容性是全项目最大单点风险，必须先过**
4. 验收：两条冒烟通过，provider_calls 无异常

### A1：数据层（1 天）
1. `migrations.rs` v17：
   ```sql
   CREATE TABLE conversations (
     id TEXT PRIMARY KEY,            -- 持久 ID（YYYYMMDD_HHMMSS_xxxxxx）
     key TEXT UNIQUE,                -- 前端窗口会话键（pet/detail）
     title TEXT,
     created_at TEXT NOT NULL,
     updated_at TEXT NOT NULL,
     last_message_preview TEXT
   );
   CREATE TABLE messages (
     id TEXT PRIMARY KEY,            -- 持久消息 ID
     conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
     role TEXT NOT NULL CHECK(role IN ('user','assistant','agent','system')),
     content TEXT NOT NULL,
     tool_calls_json TEXT,           -- 工具调用记录（JSON，用于 UI 活动卡）
     created_at TEXT NOT NULL
   );
   CREATE INDEX idx_messages_conversation ON messages(conversation_id, created_at);
   ```
2. `storage/conversation.rs`：`create_conversation`/`resume_conversation`（by key）/`list_conversations`/`append_message`/`history`/`close_conversation`/`delete_conversation`（级联删消息）
3. 测试：CRUD 全链路 + 级联删除 + 迁移幂等（沿用现有迁移测试模式）
4. 验收：`cargo test` 全绿（现有 128 + 新增）

### A2：rig Agent 封装（1.5 天）
`agent.rs` 核心：

1. **Provider 构建**：读 settings agent/code 路由（`agent_route_config` 同款逻辑：base_url/auth_mode/api_key/model）→ `openai::Client::from_url`
2. **System prompt 组装**（`build_preamble()`）：
   - `personas/arona/agent-soul.md` 原文 + SOUL 规则常量（YOU_AI_SOUL_RULES，剔掉 Hermes 专属条目：cron deliver 规则保留、SOUL.md 机制相关删除）
   - 用户自定义指令（settings.custom_instructions）
   - 记忆信封 `[YOU_AI_MEMORY_CONTEXT]`（沿用 memory_bridge 输出格式，按预算截断）
   - 工具使用纪律（与现 SOUL 一致）
3. **会话注册表**：`Mutex<HashMap<String /*key*/, ConversationState>>`；`ConversationState { id, messages: Vec<rig::completion::Message>, pending_approval: Option<ApprovalSlot> }`
4. **提交流** `agent_submit`（async 命令）：
   - 锁会话 → append user message → `agent.stream_multi_turn()`（若 rig 0.36 API 为 `stream_multi_turn`；否则用 `multi_turn` + 手动流式）——实现时以 docs.rs 0.36.0 为准
   - 事件循环：`message.delta`（Tauri emit，事件名与现 ChatPanel handler 对齐：`message.delta`/`message.complete`/`tool.start`/`tool.complete`/`approval.request`/`error`）→ 前端零改动复用
   - 工具执行：rig 工具 `call()` 内部：审批工具 → `ApprovalSlot`（oneshot channel）→ emit `approval.request` → await 用户响应（`agent_approval_respond` 命令填充 channel）→ 执行 → `tool.complete` + 把工具结果作为 assistant tool message 追加
   - 终态：无工具调用 → `message.complete`（payload 含 text/usage）
5. **中断** `agent_interrupt`：watch 信号（复用 StreamCancellation 模式）→ rig 流 drop
6. **遥测**：rig GenAI OpenTelemetry 钩子（`completion:telemetry` 或 on-stream hooks）→ 喂 `provider_calls`（begin/finish，capability="agent.chat"）——若钩子接口不顺手，退化为在提交入口包一层记录
7. **审批槽**：单会话单槽（`pending_approval`），超时（如 5 分钟）自动拒绝并继续
8. **上下文预算**：消息超预算（如 60k 字符）时丢最旧 assistant+user 对（rig 侧消息直接裁剪）
9. 测试：preamble 组装、预算裁剪、审批槽状态机（纯逻辑单测；网络调用不测）

### A3：传输层命令（0.5 天）
lib.rs 新增命令（全部 `spawn_blocking`/async 包裹）：
- `agent_submit { key, text, withMemoryContext: bool } -> { conversationId }`
- `agent_interrupt { key }`
- `agent_approval_respond { key, approvalId, decision, reason? }`
- `agent_list_conversations() -> [{id, title, updatedAt, preview}]`
- `agent_conversation_history { conversationId } -> [{id, role, content, createdAt}]`
- `agent_close_conversation { key }` / `agent_delete_conversation { conversationId }`
- `agent_active_conversation() -> { conversationId, isStreaming }`（替代 select_active_hermes_conversation 的读侧；写侧由 agent_submit 内部置位）

事件契约（tauri emit，payload 与现前端 handler 对齐）：
- `message-delta { sessionId, delta }`（sessionId=持久会话 ID）
- `message-complete { sessionId, text, status }`（status: completed/interrupted/error）
- `tool-event { sessionId, toolName, status, args?, output?, failed? }`
- `approval-request { sessionId, approvalId, toolName, description }`
- `agent-error { sessionId, message }`
- `agent-status { phase: "idle"|"streaming"|"awaiting_approval" }`（供任务面板/连接横幅）

### A4：前端迁移（1-1.5 天）
1. 新 `src/hermes/agentClient.ts`：事件订阅封装（`on(type, handler)`，对齐 gateway.on 签名）+ `submit/interrupt/respond/list/history` 命令薄封装 + `isStreaming` 状态
2. `ChatPanel.tsx`：`hermesGateway` 引用 → `agentClient`；事件 handler 的 `event.sessionId` 语义不变（持久 ID）；删 `gateway.reconnecting/disconnected/connected/session_sync` 处理（改 agent-status）；`activeRequestSessionIdRef` 守卫逻辑保留但比对持久 ID（同格式，天然正确）
3. `TaskStatusPanel.tsx`：REST 轮询 → agent_list_conversations + agent-status
4. `App.tsx`：删 gateway 相关连接状态；cron 管理 UI 改直连命令
5. `AgentSettingsDialog.tsx`：skills 商店/MCP 管理删除或折叠为「能力配置」占位；cron 管理保留（改后端）
6. 删 `gateway.ts`、`dashboard.ts`（或仅保留 cron 客户端直连）
7. 验收：打字/语音聊天、气泡、TTS、审批卡、记忆、情绪、主动提醒、cron 提醒全链路

### A5：清理与验收（1 天）
1. 删 `hermes_runtime.rs`、`you_ai_memory_mcp.rs`、patch 脚本、`hermes-runtime/` 目录、`hermes-runtime/home` 残留
2. lib.rs 清 Hermes 命令与状态（HermesRuntime manage/start_background/kill_stale 全删）
3. `cron_delivery.rs` 改直连 storage（任务列表由前端存哪？—— 决定：cron 任务持久化到 storage v18 新表 `cron_jobs`，桌面端自建调度+执行提醒，彻底脱离 Hermes jobs API）
   - 补充：`cron_jobs` 表（id/name/prompt/schedule_kind/schedule_value/enabled/next_run_at/created_at）+ 前端 cron UI 直连 + cron_delivery 轮询改读本表 + 到点投递逻辑不变
4. SOUL.md 注入机制删除；`agent-soul.md` 保持为 preamble 源
5. 全量测试 + 构建 + 桌面验收清单（聊天/语音/气泡/审批/记忆/情绪/主动/提醒/用量面板）
6. PROJECT_PROGRESS 更新（变更记录 + 阶段状态）

## 风险与对策

| 风险 | 概率 | 对策 |
|---|---|---|
| opencode 网关 function calling 不兼容 rig | 低 | A0 先冒烟；不兼容则退化为「无工具对话 + 工具走封装调用」（rig 仅当对话壳） |
| rig 0.36 API 与文档出入（stream_multi_turn 等） | 中 | 实现时以 docs.rs/本地源码为准；锁定版本 |
| 审批暂停与 rig 工具循环的异步兼容 | 中 | 工具 `call` 内 await oneshot；超时自动拒绝 |
| 前端迁移遗漏（事件名/字段差异） | 中 | 事件契约先冻结为文档，前端 handler 逐一对齐；分窗口验证 |
| 上下文预算/长对话退化 | 中 | 预算裁剪 + 超长自动开新会话提示 |
| 迁移期间 Hermes 仍可用作对照 | - | 灰度：新内核跑新会话，旧内核保留到 A5 验收后再删 |

## 验收清单（A5 最终）

1. 桌宠/聊天双窗口打字与语音对话全通（流式、气泡、TTS、中断）
2. 工具调用 + 审批卡（终端类）全通；拒绝/批准两分支
3. 记忆：召回注入 + 提炼入库 + 管理页全通
4. 情绪评估 + 表情联动；主动提醒（观察洞察/签到）正常
5. 一次性/周期提醒到点投递（卡片+气泡+语音），任务列表准确
6. 用量面板有 agent.chat 记录；provider_calls 无异常
7. 冷启动无 Hermes 痕迹（无 hermes 进程、无 9120、无 hermes-runtime 目录）
8. 体积：安装包不含 ~190MB 运行时
