# you_ai 三阶段升级设计：外部编码 Agent / 移动通道 / Minecraft 化身

- **日期**：2026-08-22
- **参考项目**：luckui/HiyoriAI（Electron+TS，MIT；参考快照在本地临时目录研究，不引入其代码许可证冲突——仅借鉴协议与架构设计，代码全部重写为 Rust/TS）
- **目标项目形态**：Tauri 2 + Rust（rig 进程内 Agent 内核）+ React 19
- **落地顺序**：阶段一 Codex 外部编码 Agent → 阶段二 微信 iLink 通道 → 阶段三 Minecraft 化身

## 关键调研结论（修正此前认知）

1. **HiyoriAI 并未使用 `@openai/codex-sdk`**：实际接入是 spawn `@openai/codex` 包的 CLI，以 `codex app-server --stdio` 常驻子进程跑**换行分隔 JSON-RPC**。这正好契合本项目"Rust spawn Codex CLI"的既定路线，且比 `codex exec --json` 能力强：支持 `thread/resume`（线程恢复）、`turn/interrupt`（粒度中断）、`thread/list`（项目/任务发现）。
2. **微信 iLink 是纯 HTTP 长轮询协议**（无 WebSocket），6 个端点 + 1 个 CDN 上传；Rust 用 reqwest 可实现。媒体上传需 AES-128-ECB + 手动 PKCS#7，有若干协议坑（见阶段二）。
3. **Minecraft 化身的 mineflayer 生态只有 Node 实现**：采用 Node sidecar 子进程 + stdio JSONL 命令/事件协议（协议形状可直接借鉴 HiyoriAI 的 `MinecraftCommand`/`MinecraftWorkerMessage`）。4 个 patch-package 补丁（寻路卡死/门梯子/氧气归属/工具 OOM）需随 sidecar 保留。

## 阶段一：Codex 外部编码 Agent

### 架构

```
LLM 工具调用                Rust 侧                           外部进程
┌─────────────────┐   ┌──────────────────────┐   ┌─────────────────────────┐
│ coding_agent     │→ │ CodexRuntimeManager   │→ │ codex app-server --stdio│
│ codex_projects   │   │  ├ AppServerClient    │   │ (JSON-RPC over stdio)   │
└─────────────────┘   │  ├ SessionRouter       │   └─────────────────────────┘
                      │  └ Discovery           │
                      └──────────┬───────────┘
                                 │ 完成/失败事件
                                 ▼
                      前端监听 coding-agent-result
                      → 以系统触发消息提交主 Agent
                      → 阿洛娜用人格口吻向用户转述
```

### 模块划分（src-tauri/src/codex/）

- `client.rs`：`CodexAppServerClient`。spawn codex CLI（PATH 解析，Windows 兼容 `codex.cmd`）；stdin 写 `{id, method, params}\n`，stdout 逐行解析；带 id 无 method = 响应（pending map + 30s 超时）；带 method = 通知/服务端请求 → broadcast。握手 `initialize {clientInfo:{name:"you_ai"}}`。
- `runtime.rs`：线程/轮次操作——`thread/start`（`{cwd, model?, approvalPolicy:"never", sandbox:"danger-full-access", serviceName:"you_ai", threadSource:"you_ai"}`）、`thread/resume`、`turn/start`（`{threadId, input:[{type:"text",text}], cwd, approvalPolicy:"never", sandboxPolicy:{type:"dangerFullAccess"}, model?, effort?}`）、`turn/interrupt`。通知 → 内部事件映射（turn/started→running；item/agentMessage/delta→delta；item/completed 按 type 分发；turn/completed→completed/failed；thread/status/changed 补充状态）。
- `discovery.rs`：`thread/list` 分页拉取（limit 100，上限 500），按规范化 cwd 分组为项目摘要，支持项目名模糊解析（matched/ambiguous/not_found）与任务列表。
- `router.rs`：会话绑定——`conversation\0cwd` scope key → thread_id；同一 Hiyori 会话可管理多项目；resume-first（给了 cwd 且该目录恰好 1 个近期任务→自动恢复；多个→返回选项让用户选）。完成事件格式化为 `【异步结果通知】来源/状态/任务/结果/请基于以上结果回复用户。`。
- `mod.rs`：`CodexManager` 单例（AppHandle 级 State），懒启动 app-server，进程退出自动重启一次，连续失败则报错并停用。

### 存储

迁移 v17 新增 `codex_sessions` 表：`id / conversation_id / thread_id / cwd / model / effort / status(running|completed|failed|interrupted) / task_preview / result_text / created_at / updated_at`。重启后可据此恢复绑定与 thread/resume。

### 工具（agent_tools.rs 新增，均入 builtin_tool_names）

1. `coding_agent`：`action: send|status|sessions|stop`；参数 `task, cwd, resume_thread_id?, model?, effort?(low|medium|high)`。**send 需审批**（修改任意目录代码，高危），status/sessions/stop 免审批。无人值守强制 `approvalPolicy=never + danger-full-access`（与 HiyoriAI 一致——审批门在本工具调用处，不在 Codex 侧）。
2. `codex_projects`：`action: list_projects|list_tasks|resolve_project`；免审批只读。

### 审批与安全

- `coding_agent send` 走既有审批卡（H5 修复后已带参数预览，用户可看到 cwd 与 task）。
- Yolo 模式放行但保留诊断日志。
- cwd 必须存在且为目录；拒绝盘符根目录（`C:\`）这类过宽目标。

### 前端

- `agentClient` 增加 `coding-agent-result` 事件监听：收到后把通知文本作为系统触发消息提交到对应会话（复用 P8 一次性注入语义：只注入拿到结果的会话）。
- 聊天流中展示 Codex 进度（tool-event 复用现有渲染）。

### 不做（阶段一范围外）

- 批量父子任务树（HiyoriAI batchRunner）——归入后续独立迭代。
- Codex 进度的终端块面板（terminal block UI）——首版只在完成时汇报。

## 阶段二：微信 iLink 通道

### 架构

```
微信用户 ←→ ilinkai.weixin.qq.com ←(HTTP 长轮询 35s)→ src-tauri/src/bridge/wechat.rs
                                                          │ 入站消息打标签 [来源：微信|用户：xxx]
                                                          ▼
                                              绑定会话 → agent.submit（走既有单飞/审批）
                                                          │ 回复
                                                          ▼
                                              sendmessage（带 context_token）→ 微信
```

### 协议要点（实现时必须遵守）

- 端点：`ilink/bot/get_bot_qrcode?bot_type=3`、`get_qrcode_status`、`getupdates`（长轮询 35s，客户端超时 40s，超时视为空轮询不计失败）、`sendmessage`、`sendtyping`、`getuploadurl` + CDN 上传。
- 请求头：`AuthorizationType: ilink_bot_token`、`Authorization: Bearer <token>`、`X-WECHAT-UIN`（每请求随机 u32→base64）、`iLink-App-Id: bot`、`iLink-App-ClientVersion: 131584`；body 统一带 `base_info:{channel_version:"2.2.0"}`。
- 扫码登录状态机：wait→scaned→（scaned_but_redirect 换 host）→confirmed；QR 过期最多刷新 3 次；总超时 8 分钟。凭证落盘（走既有 DPAPI 加密存储，不落明文）。
- `get_updates_buf` 游标**每次响应后立即持久化**（防重启重放）；`context_token` 按用户缓存，发消息必带——这是回复路由的关键。
- 异步结果：微信采用"待领取"模型（`【待领取消息】` 前缀，下次该用户发消息时先投递）；同时实测持有 context_token 时直接 sendmessage 主动推送是否可行，可行则改推送。
- 文本 4000 字符分片，按 char 边界切，片间 350ms 防限流。
- 语音回复首版降级为 WAV 文件发送（SILK 编码 Rust 无成熟 crate，后续可用 silk-wasm+wasmtime 升级真语音气泡）。
- 媒体上传：AES-128-ECB + 手动 PKCS#7；`aes_key` 字段是 hex 字符串的 base64；`encrypt_query_param` 从 CDN 响应头 `x-encrypted-param` 取。
- 凭证失效检测：连续 ret!=0 → 判定失效 → 通知 UI 重新扫码（HiyoriAI 的空白，我们补上）。

### 安全

- 增加**允许用户白名单**（HiyoriAI 微信侧没有白名单，任何扫码加 bot 的人都能对话——我们不继承这个缺口）。
- 入站消息走既有审批/权限体系；terminal/file_write 等照样弹审批卡（微信侧无法弹卡，审批超时即拒绝——需在提示词中说明）。

## 阶段三：Minecraft 化身（Node sidecar）

### 架构

```
Rust 主进程 ←(stdio JSONL: command/response/event)→ Node sidecar（mineflayer bot）
     │                                                  │
     │ LLM 工具 minecraft_companion / minecraft_goal     │ pathfinder/collectblock/pvp/auto-eat
     ▼                                                  ▼
主会话对话管道（游戏聊天=一条用户消息）              Minecraft LAN 服务器（离线认证）
```

- sidecar：独立 npm 包（`src-tauri/sidecar/minecraft/`），`node worker.js`，协议照搬 HiyoriAI 的 `MinecraftCommand{ id, action, payload }` / `{ response | event }`（action：discover/connect/disconnect/status/say/snapshot/execute-action/cancel-action/follow/stop）。
- LAN 发现：UDP 组播 `224.0.2.60:4445` 监听 1.5s，解析 `[MOTD]..[/MOTD][AD]port[/AD]`，TCP 探活本机优先。
- 打包：`tauri.conf.json` bundle resources 携带 sidecar（node 可执行用 `process` 不可用——Windows 需内嵌 node.exe 或要求用户装 Node LTS；首版要求外部 Node，设置页可配路径）。
- 单目标槽：一句话目标 → 后台子代理（复用 DelegateTaskTool 模式）+ `minecraft_action` 工具集 + "最后动作非成功不许收尾"闸门 + checkpoint 交接。
- 生存反射：auto-eat 插件、氧气≤10 紧急上浮/回最近安全点、6 格内敌对生物防御、岩浆避让注入 movements。
- 游戏聊天入向：消息进绑定会话（trigger=minecrat），回复 say 进游戏 + 复用 TTS 朗读。
- 4 个 mineflayer 补丁用 patch-package 保留在 sidecar 包内。

## 风险与对策

| 风险 | 对策 |
|---|---|
| codex app-server 协议未公开、版本漂移 | client 层做能力探测；initialize 失败/未知方法时降级报错文案；锁定测试用 codex 版本记录于文档 |
| 微信 iLink 属灰色协议 | 明确写进 README 风险提示；凭证加密存储；白名单兜底 |
| Node sidecar 体积/分发 | 首版外挂 Node（设置页配路径），安装包不膨胀；后续再评估内嵌 |
| 三阶段工作量 | 每阶段独立验收（回归 + 文档更新）后再开下一阶段 |
