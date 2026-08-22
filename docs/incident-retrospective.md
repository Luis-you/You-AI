# 问题复盘与预防机制（2026-08-05）

本文档综合 2026-08-04~08-05 内核切换期间反复出现的问题，归纳根因模式，固化预防规则与自动化防护，避免「打地鼠」式修复。

## 一、问题清单与根因模式

### 模式 1：前后端契约无单一事实源（发生 4+ 次）

| 问题 | 现象 | 根因 |
|---|---|---|
| 命令名不匹配 | `set_agent_permissions`（前端）vs `save_agent_permissions`（Rust）→ invoke 报错 | 前端手写 invoke 字符串，无类型共享 |
| 参数形状不匹配 | `agent_submit` 传 `{input:{...}}`，Rust 是平铺参数 → missing key | 同上 |
| 事件字段不匹配 | Rust 发 `approvalId`，前端读 `approval_id` → 审批卡 token 为空被吞 | 事件 payload 字段命名无契约 |
| ID 格式不匹配 | 持久 ID vs 短 ID 做守卫比较 → 气泡永不显示 | 两种 ID 语义未文档化 |

**规则**：
- 前端所有 invoke/事件访问**必须**通过 `src/hermes/agentClient.ts`（命令封装）与 `normalizePayload`（事件字段映射），禁止在组件里直接读原始 payload 字段或手写 invoke 字符串；新增命令/事件必须同步更新契约。
- Rust 命令参数统一 camelCase serde 结构体（`#[serde(rename_all = "camelCase")]` 已约定）。
- ID 语义：**唯一使用持久会话 ID**（storage conversations.id）；事件 sessionId 即持久 ID，运行时短 ID 概念已废弃。

### 模式 2：异步/阻塞纪律（发生 2 次，均 panic）

| 问题 | 现象 | 根因 |
|---|---|---|
| `tavily_request` 用 `reqwest::blocking` | tokio panic `Cannot drop a runtime...` → 提交中断、消息消失 | async 命令里裸用 blocking client |
| `McpRuntime` 用 `tokio::sync::Mutex::blocking_lock` | 同上 panic（async 提交线程） | async 上下文调用 blocking_lock |

**规则**：
- **async 上下文（`#[tauri::command] async fn`、工具 `call`、spawn 任务）内禁止：`reqwest::blocking`、`blocking_lock`、`block_on`、`block_in_place`。**
- 需要阻塞 IO 时：`tokio::task::spawn_blocking` 包裹；或直接用 async client。
- 内部锁用 `std::sync::Mutex`（临界区短、无 await），不要用 `tokio::sync::Mutex::blocking_lock`。
- 自动检查：`scripts/check-rust-discipline.ps1`（见第四节）。

### 模式 3：UI 守卫分散重复（发生 3 次）

| 问题 | 现象 | 根因 |
|---|---|---|
| 新建按钮 `disabled={isStreaming}` | 任务进行中无法新建 | 按钮禁用与逻辑守卫两处判断，改守卫漏改按钮 |
| 历史列表切换按钮 `disabled={isStreaming}` | 任务进行中无法切换会话 | 同上 |
| 发送/切会话逻辑守卫 | 与按钮禁用语义不一致 | 无单一来源 |

**规则**：
- 按钮禁用与逻辑守卫统一由 `src/components/chatGuard.ts` 提供（见第五节）：
  - `canCreateSession` / `canSwitchSession`：任务进行中**允许**（按会话并发语义）；
  - `canDeleteSession`：任务进行中**禁止**（防删任务会话）；
  - `canSubmit(conversationId)`：同会话流式中禁止（并发会话允许）。
- JSX 与逻辑函数**都引用这些集中判断**，禁止再散写 `disabled={isStreaming}` 或在逻辑里另写条件。

### 模式 4：网络/配置环境（发生 2 次）

| 问题 | 现象 | 根因 |
|---|---|---|
| Tavily key 丢失 | 子代理「没有联网检索工具」 | key 曾存放于 Hermes `.env`，清理时未迁移成功；设置页无配置入口 |
| Tavily 海外 API 直连超时 | 子代理「搜索失败」 | reqwest 不读系统代理（WinINET），Clash 代理未生效 |

**规则**：
- 环境依赖（key、代理、目录）必须**有设置页入口**（Tavily Key 已加；key 类敏感信息走凭据管理器）。
- 需要访问海外 API 的网络客户端统一启用 `system-proxy`（reqwest feature 已加）。
- 失败文案必须包含可诊断信息（HTTP 状态/错误正文），不得静默。

### 模式 5：时序/并发语义演进残留（发生 2 次）

| 问题 | 现象 | 根因 |
|---|---|---|
| 事件分流 ref 设置时机 | 提交进行中事件全被过滤 → 一直「组织语言中」 | 分流新增后 ref 在提交完成后才设置（onSessionReady 时机） |
| 全局单飞 → 按会话并发 | 并发升级后旧守卫（sharedConversationStreaming）残留 | 语义演进未清理旧状态 |

**规则**：
- 事件分流绑定时机：**Rust 提交早期广播 `agent-conversation-ready`，前端立即设置 ref**（onSessionReady 仅作兜底）。事件时序契约见第二节。
- 语义变更（如单飞→并发）必须全仓清理旧状态引用（`active_streaming` 全局字段已删除，`sharedConversationStreaming` 仅保留 detail 跟随/轮询语义）。

### 模式 6：上限/配置被覆盖（发生 1 次）

| 问题 | 现象 | 根因 |
|---|---|---|
| `multi_turn(8)` 覆盖 builder 的 16 | MaxTurnError: reached max turn limit: 8 | 两处配置轮次上限不一致 |

**规则**：Agent 轮次上限只在一个常量定义（`MAX_TURNS`），builder 与 `.multi_turn()` 都引用它，禁止两处写死。

## 二、事件时序契约（当前事实，改动前先更新此处）

```
提交：submit(key, text)
  1. Rust：会话准备（create/resume）→ 同会话单飞检查（streaming=true）→ append user 消息
  2. Rust：emit agent-conversation-ready {sessionId}   ← 前端在此设置事件分流绑定
  3. Rust：build agent（MCP 连接失败发 agent-error，非致命）
  4. Rust：emit agent-status {phase: streaming}
  5. 流式：message-delta（hook on_text_delta）/ tool-event / approval-request 按需
  6. Rust：message-complete {sessionId, text, status}（completed/interrupted/error）
  7. Rust：agent-status {phase: idle}；maybe_compress_history（后台异步）
  8. 前端：agentClient.submit resolve → onSessionReady（兜底设置绑定）→ finally 清理
```

- 事件均带 `sessionId`（持久 ID）；前端 handler 只处理 `sessionId === activeRequestSessionIdRef.current` 的事件；`agent-status` 无 sessionId（全局）。
- 审批 `approval_id = {conversation_id}-{seq}`，按会话天然隔离。
- 切走会话：前端把 `activeRequestIdRef`/`activeRequestSessionIdRef` 置 null，后续事件被过滤，提交继续在后台跑。

## 三、开发纪律（变更代码前必读）

1. **契约**：改命令/事件字段 → 同步 `agentClient.ts`（invoke 封装 + normalizePayload 映射）；事件 payload 一律 camelCase，前端映射层转前端需要的形式。
2. **异步**：async 内禁 blocking（见模式 2 规则）；新增工具/命令后跑 `scripts/check-rust-discipline.ps1`。
3. **守卫**：按钮禁用/逻辑守卫用 `chatGuard.ts`；新增交互（发送/切换/删除/新建）先查守卫语义。
4. **会话并发**：同会话单飞、跨会话并行；`streaming` 状态按会话（`ConversationRuntime.streaming`）。
5. **轮次上限**：只改 `MAX_TURNS` 常量（agent.rs）。
6. **删除代码**：语义变更后 grep 旧符号（`active_streaming` 已删；`sharedConversationStreaming` 仅限 detail 两处语义）。

## 四、自动化防护

- `scripts/check-rust-discipline.ps1`：
  1. 扫描 `agent_tools.rs / agent.rs / mcp.rs / cron_delivery.rs / lib.rs` 中 `reqwest::blocking` 出现位置，要求其外层为 `spawn_blocking` 或属于 sync 命令文件（白名单：`lib.rs` 的 `apply_blocking_auth`/`fetch_provider_models` 属 sync 命令路径）；
  2. 扫描 `blocking_lock` / `block_in_place` / `block_on`：全部禁止（应为 0）；
  3. 扫描前端 `disabled={isStreaming}`：白名单仅「删除会话」按钮，其余出现即报错；
  4. 扫描前端组件中直接 `event.payload.` 读取：仅允许在 `agentClient.ts` 内。
- Rust 测试 `contract_command_names_present`（storage/mod.rs tests）：断言关键命令仍注册（防误删）。

## 五、chatGuard.ts（守卫单一来源）

见 `src/components/chatGuard.ts`，语义：
- `canCreateSession(streaming)` → 始终 true（并发）；
- `canSwitchSession(streaming)` → 始终 true（并发）；
- `canDeleteSession(streaming)` → `!streaming`；
- `canSubmit(streaming, sessionStreaming, conversationId)` → `!streaming && !sessionStreaming(conversationId)`。

## 六、已知限制（记录在案，后续处理）

1. detail 窗口切到非活跃会话时，`sharedConversationStreaming` 反映活跃会话流式 → 该会话历史不自动轮询（手动加载可用）；待优化为按显示会话查询。
2. 子代理/技能执行不记录 provider_calls 用量（观察性缺口）。
3. MCP 多服务器同名工具冲突（注册时已过滤与内置重名；服务器间重名由配置层避免）。
