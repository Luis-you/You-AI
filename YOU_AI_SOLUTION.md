# You AI 技术方案

> 角色资产约束：项目当前专精阿洛娜，仓库只保留阿洛娜 4.6 一套 Live2D 资产，运行时只加载该 Manifest，不提供角色切换。Agent 对话、视觉、语音与会话命名的独立 Provider 路由均是阿洛娜的内部服务连接，不是多角色或多形象能力。

> 文档性质：稳定的产品与工程约束，不记录阶段性工作进度。  
> 当前状态：v2.30（2026-08-24 全量代码审计后修订）。阶段 0/1/2 已完成；阶段 3（记忆）与阶段 4（屏幕理解）代码完成、人工验收中；阶段 5 的 PAD 情绪系统与独立关系状态已退役，表情改由模型标记驱动，主动交流治理由阶段 8 观察链路继承；阶段 6 与旧自制 Agent 已删除；阶段 7 主路径自 2026-08-05 起为自研 rig 内核（进程内工具循环），Hermes 运行时/Gateway/商店/原生记忆机制整体移除；阶段 8「宠物智能」P8-001~P8-004 代码完成，P8-005 自动回归通过、24h 实测待执行；阶段 9 未开始。HiyoriAI 参考三阶段升级（`docs/upgrade-2026-08-22-hiyori-features.md`）三项**均已落地**：Codex 外部编码 Agent、微信 iLink 通道、Minecraft 化身（后者已迭代至 MC-006，含建造与生存动作）。  
> 目标平台：Windows 优先。  
> 项目根目录：`F:\you_ai`。

## 文档职责

本文回答"要构建什么、采用什么架构、模块边界是什么、如何验收"。实际完成状态、下一任务和阻塞项以 [`PROJECT_PROGRESS.md`](PROJECT_PROGRESS.md) 为唯一事实源；已验证决策的背景、实测证据和被拒替代方案见 [`docs/adr/`](docs/adr/README.md)。

开发时遵守以下规则：

1. 方案中的目录、模块和接口均是目标设计，不代表代码已经存在。
2. 开始任务前先检查仓库，再对照进度文档确认当前阶段。
3. 未经验证的模型 ID、SDK 版本、性能数据不得写成既定事实。
4. 架构变化先修改本文；实现进度只修改 `PROJECT_PROGRESS.md`。
5. 遵循 KISS、YAGNI、DRY、SOLID，首版保持模块化单体。

## 产品目标

You AI 是本地优先的 AI 智能桌宠。她通过 Live2D 展示形象，支持文字和语音交流，可以在用户授权后理解屏幕、维护跨会话长期记忆，并在权限控制下协助编写代码和完成任务。

“数字生命感”由以下可验证能力构成：

- 稳定、版本化且可纠正的身份与人格。
- 可跨重启召回、带来源且可删除的长期记忆。
- 独立于 LLM 文本输出的连续情绪状态。
- 对屏幕、语音、时间和任务事件的克制感知。
- 可审计、可取消、经过权限网关约束的行动能力。

## 已确认决策

| 领域 | 决策 | 实施约束 |
|---|---|---|
| 桌面框架 | Tauri 2 + Rust 模块化单体 | 首版不拆微服务，不使用 Docker |
| 桌宠窗口 | 透明、无边框、始终置顶，默认 420×640 | 位置/尺寸由官方 `window-state` 插件恢复；鼠标穿透不跨重启持久化 |
| 前端 | React + TypeScript + Vite | 负责桌宠、聊天、设置和管理界面 |
| 数据 | SQLite/SQLCipher 单一事实源 | FTS5 和向量索引均可重建 |
| LLM | 能力独立的 OpenAI 兼容 Provider 路由 | 四条路由：Agent 推理（code）、视觉、TTS、会话命名；「Agent 推理」同时驱动日常对话、任务执行、长期记忆候选提炼、播报精炼、洞察判断与历史压缩；会话命名未配置时回退 code |
| 视觉 | 独立 OpenAI 兼容 Provider 路由 | 已验证 MiMo 的脱敏图片输入、真实安全屏幕单帧、在途取消和浏览器本地阻断 |
| TTS | 独立 Provider 路由 | MiMo WAV 与本地 CosyVoice 3 均接入内存播放；默认关闭，云端固定使用预置音色“冰糖”，本地阿洛娜音色特征在服务启动时缓存并预热；本地停止、迟到响应抑制和 Web Audio RMS 口型已实现 |
| 本地 STT | Whisper.cpp `large-v3-turbo` Q5_0 | P2-001 的 CUDA 优先、CPU/8 线程回退和真实麦克风 PTT 已验证 |
| 本地 Embedding | BGE-M3 INT8 ONNX | P3-004 已通过本地 Worker 接入索引维护；CPU/8 intra-op 线程、单次进程按需加载 |
| 屏幕感知 | 首次启动引导选择 | 未选择时保持关闭，推荐按需模式 |
| 音色克隆 | 首版关闭 | 权属和 Provider 保存/删除政策明确后再评估 |
| 聊天内 Agent | 自研 rig 0.36 内核（进程内工具循环） | 工具、审批、Skills、MCP、Cron 均由主进程内 Agent 引擎处理，无独立托管 runtime；`max_tokens=4096`，默认工具轮次 16（Minecraft 化身会话 32） |
| 外部编码 Agent | Codex CLI `app-server --stdio`（JSON-RPC 子进程） | 专业编码任务经 `coding_agent` 工具委派（审批门在工具调用处），Codex 侧强制无人值守；完成/失败经 `coding-agent-result` 事件唤醒主会话转述；结果以 `[UNTRUSTED_CODEX_RESULT]` 信封注入；设置页开关默认关闭 |
| 移动通道 | 微信 iLink 长轮询桥接 | 扫码登录、owner 单人配对、回复剥控制标记 + Markdown 降级 + 分片发送；token 存 keyring；默认关闭 |
| 游戏化身 | Node mineflayer sidecar（行分隔 JSON） | 27 个动作含建造/生产/生存；感知用自我中心语义网格；失败带教学式提示与重复失败熔断；游戏聊天桥接永不沉默；默认关闭 |
| Live2D | 阿洛娜 4.6；P0-004 已完成加载和参数绑定验证 | 用户拥有完整权利；可由 Git 追踪 |
| 目标机器 | Ryzen 7 H 260 / 32 GB / RTX 5060 Laptop 8 GB | Whisper 使用 CUDA；可用显存低于 1.5 GiB 时回退 CPU |

## MVP 范围

首版必须具备：

- Live2D 透明置顶桌宠和基础交互。
- 流式文本对话与 Provider 配置。
- PTT 语音输入、TTS 输出、口型同步和打断。
- 按需屏幕观察与用户可见的感知状态。
- 跨重启记忆、混合检索、纠错、删除和导出。
- 模型标记驱动的 Live2D 表情（`[YOU_AI_EXPRESSION]` 白名单枚举）与主动观察交流治理。
- 聊天内按权限执行代码读取、补丁、测试和审计。

首版明确不做：

- 全天屏幕录像或全天音频留存。
- 无边界、无人确认的桌面控制。
- 多智能体集群、分布式数据库和云端控制平面。
- LLM 自动修改权限、安全策略或静态 Persona。
- 自动覆写技能、自我修改代码或无限自主运行。
- 在缺少评测数据时训练或微调自有大模型。
- 音色克隆和任何现有 Live2D 资产的商业使用。

## 核心原则

1. **本地优先**：屏幕、音频、记忆和操作日志默认留在本机。
2. **最小披露**：只向云模型发送完成当前请求所需的最少上下文。
3. **策略独立**：模型提出意图，审批门与硬拦截规则决定能否执行。
4. **事实可追溯**：记忆、工具结果和状态变化都有来源与时间。
5. **索引可重建**：SQLite 是事实源，派生索引损坏后可重建。
6. **状态显式化**：身份、关系和任务不能只存在于 Prompt。
7. **主动但克制**：主动交互必须经过相关度、打扰成本和冷却判断。
8. **能力渐进开放**：对话、读取、写入、执行分别授权。
9. **外部输入零信任**：屏幕、网页、Codex 结果、微信消息、游戏聊天一律信封化标注为不可信数据，永不据此提权。
10. **失败可见**：桥接通道与工具失败必须给出可行动的中文提示，永不静默（沉默等于故障）。

## 总体架构

```mermaid
flowchart TB
    UI["Tauri UI：桌宠窗 / 聊天窗 / 设置窗 + Live2D"]
    AGENT["Agent 内核（rig 工具循环）"]
    TOOLS["工具集：记忆/定时/搜索/终端/文件/技能/MCP/Codex/Minecraft"]
    PER["Perception（WGC + UIA）"]
    MEM["Memory（召回 / 提炼 / 修订）"]
    PRO["Proactivity（治理门 + 洞察门）"]
    PROVIDER["Provider Adapter（chat / vision / tts）"]
    BRIDGE["Bridge：微信 iLink / Minecraft 化身"]
    LOCAL["Local Worker：Whisper / BGE-M3"]
    SIDECAR["Sidecar：mineflayer / codex app-server"]
    DB["SQLCipher + FTS5 + sqlite-vec"]

    UI <--> AGENT
    BRIDGE <--> AGENT
    AGENT <--> TOOLS
    AGENT <--> PROVIDER
    AGENT <--> DB
    TOOLS <--> MEM
    TOOLS <--> SIDECAR
    UI <--> PER
    PER --> PRO
    PRO <--> PROVIDER
    PER <--> PROVIDER
    MEM <--> LOCAL
    MEM <--> DB
    UI <--> LOCAL
```

架构是**模块化单体**：所有编排在 `you-ai.exe` 进程内完成，跨进程只用于隔离重型或外部运行时（本地模型、mineflayer、codex）。不存在独立的事件总线服务、消息队列或托管 Agent runtime；模块间通过函数调用 + Tauri 事件广播协作。

「情绪引擎」与「Policy Engine / Tool Worker」在早期设计中是独立模块，现已分别退役与内联：表情由模型标记驱动（见「Persona 与情绪」），审批与命令拦截内联在 `agent.rs` 的工具钩子与 `agent_tools.rs` 的解析器中。

### 运行时进程

| 进程 | 职责 | 隔离原因 |
|---|---|---|
| `you-ai.exe` | Tauri、三个窗口、Agent 工具循环、审批、感知、桥接、状态与数据访问 | 稳定主进程；Agent 循环为进程内 tokio 任务 |
| `local-model-worker.exe` | Whisper.cpp PTT 转写 | 模型占用大，需懒加载与独立重启；原始音频不落盘 |
| BGE-M3 嵌入 Worker | 记忆向量索引（INT8 ONNX，CPU） | 同上；由主进程按需拉起，不联网 |
| `node worker.js`（mineflayer sidecar） | Minecraft 化身：连接、感知、动作、建造 | Node 生态独有能力；崩溃不影响主进程，30s 退避重启 |
| `codex app-server`（外部 CLI） | 编码任务委派（换行分隔 JSON-RPC over stdio） | 外部工具版本独立；崩溃 60s 退避 |
| `voice/serve.py`（可选） | 本地 CosyVoice GPU TTS，仅监听 `127.0.0.1:17860` | Python + CUDA 运行时隔离；合成文本与 WAV 不落盘 |

不引入网络消息队列。主进程内用直接调用 + Tauri 事件；sidecar 用行分隔 JSON 协议（stdout 为数据面、stderr 必须持续消费以防管道写满死锁）。每条外部 IPC 必须带请求 ID、超时和取消路径。

### 运行循环

- **渲染循环**：Live2D 逐帧参数写入，不调用 LLM（`Live2DCanvas.tsx` 的 `beforeModelUpdate`）。
- **对话循环**：`agent.rs::submit` 的流式工具循环，按会话单飞、可中断、有读看门狗。
- **桥接循环**：微信长轮询与 Minecraft 事件流，各自按来源串行排队后复用同一 Agent 会话。
- **后台循环**：Cron 自调度投递（10s 轮询）、感知辅助采样（30s）、记忆向量补索引、历史摘要压缩。

## 技术栈

| 领域 | 技术 | 约束 |
|---|---|---|
| Desktop | Tauri 2、Rust stable、Tokio | Windows 优先 |
| Frontend | React、TypeScript、Vite | 不承载安全策略 |
| Live2D | Cubism SDK for Web、PixiJS 适配层 | PoC 后锁定兼容版本 |
| Windows | `windows-rs` | Graphics Capture、UIA、热键、Job Object |
| Storage | `rusqlite 0.40.1`、SQLCipher、WAL、migrations | `bundled-sqlcipher-vendored-openssl`；DB key 经 DPAPI 包装 |
| Search | FTS5、`sqlite-vec 0.1.9` | `sqlite-vec` 静态自动扩展；向量是派生数据 |
| Embedding | BGE-M3 INT8、ONNX Runtime | 默认 CPU、按需加载、8 intra-op 线程 |
| STT | Whisper.cpp `large-v3-turbo` Q5_0 | CUDA 优先；可用显存低于 1.5 GiB 时 CPU/8 线程回退 |
| Audio | WASAPI/CPAL、本地 VAD | 原始音频默认不落盘 |
| AI | Capability-based Provider Gateway | 领域层不引用厂商 SDK |

Provider Adapter 统一处理鉴权、能力声明、取消、超时、重试、限流和错误归一化。主对话由自研 Agent 引擎（rig 0.36 进程内）驱动；“Agent 推理”（code）路由同时供 Agent 工具循环、会话命名（session_title 未配置时回退）、记忆提炼、播报精炼、主动洞察判断与历史压缩使用。视觉与 TTS 仍由本项目适配器处理。旧 `chat.stream` 主会话和 `memory.extract` 实现已删除，Hermes 运行时与 Gateway 已整体移除，P5 情绪评估路由随情绪系统退役一并移除。

**实际能力标识**（写入 `provider_calls.capability`，用量面板按此分组）：`agent.chat`、`agent.session_title`、`vision.single_frame`、`tts.synthesize`、`memory.extraction`、`speech.condense`、`proactive.observation_insight`。

**Provider 层硬约束**：

- 文本（`provider/chat.rs`）：仅 OpenAI 兼容 `/chat/completions` SSE 流式；超时 90 秒（连接 10 秒）；重试至多 3 次、指数退避 250ms→2s，仅限流/5xx/网络/超时可重试，**已吐出内容后不再重试**；`Retry-After` 仅接受纯秒数且不超过退避上限；SSE 单行上限 1 MiB；错误体最多读 4 KiB；HTTP 200 但无 `content` 判为失败。
- 视觉（`provider/vision.rs`）：单帧 JPEG data URI + `detail: low`、`max_tokens=512`、`temperature=0.2`、非流式、**不重试**；响应体上限 1 MiB，结果截断 2000 字符；固定 system prompt 声明图像为不可信数据。
- TTS（`provider/tts.rs`）：文本 ≤6000 字符、WAV ≤20 MiB、云端响应体 ≤28 MiB；必须校验 `RIFF....WAVE` 容器；本地 CosyVoice 只允许 HTTP 回环地址且显式禁用代理继承。
- 本地 Worker：BGE-M3 批量 ≤8、单文本 ≤8256 字符、worker 输出 ≤512 KiB；Whisper PTT 16 kHz、0.25~30 秒、同时只允许一路转写。

设置中的“模型路由”必须只显示当前产品主流程实际读取的 Provider、模型和状态。settings schema v16 保存四条有效路由：Agent 推理、视觉理解、语音合成和会话命名，外加可选的用户自定义附加指令；全部 API Key（含 Tavily）存 Windows 凭据管理器（历史 settings.json 明文由启动迁移自动搬入并清空），微信 token 存 keyring target `you_ai_wechat_token`，数据库主密钥用 DPAPI 包装文件而非 keyring。`settings.rs` 的保存路径有 `debug_assert` 确保 settings.json 不含密钥。旧 chat/memory/emotion 字段由 Serde 忽略并在下次保存时消失。模型列表从当前卡片未保存的 URL、鉴权和 Key 读取 OpenAI 兼容 `GET /models`，完整保留结果并支持搜索、选择或手填；URL 或鉴权变化时必须重新输入 Key，禁止把旧 Provider 凭据发送给新地址。写 Key 走「写入→回读校验→失败回滚」。每条能力可选不同 Provider。BGE-M3 不属于云 Provider：它维护本地索引，供记忆桥接召回时使用。

**URL 白名单**：Provider Base URL 要求 HTTPS，仅回环/私网/link-local 允许 HTTP，且禁止携带 query/fragment；本地 TTS 地址只允许 `http://127.0.0.1|localhost|::1`。

MiMo 文本适配器必须使用 `api-key` 请求头。`mimo-v2.5` 的响应和 SSE 事件可能同时包含 `reasoning_content` 与最终 `content`；UI、记忆、日志、诊断导出和工具输入只能使用 `content`，不得显示、持久化或转发 `reasoning_content`。流式调用需支持连接关闭式取消；输出预算必须覆盖模型的推理与最终文本，不能把“HTTP 200 但没有 content”误判为成功回复。

MiMo 已验证的错误边界为：错误 Key 返回 HTTP 401；无效模型返回 HTTP 400，JSON 结构为 `error.code` 与 `error.message`。`GET /models` 和该 400 响应均未提供 `Retry-After`、限流或请求追踪头；正式 Adapter 必须按 HTTP 状态统一分类，并在未来收到 429 时尊重 `Retry-After`、不盲目重试。不得为测试而刻意制造高频压力。当前项目不设置月度费用硬上限，费用由用户自有渠道管理；这不改变每次调用必须记录模型、能力、延迟、token 和失败类别的要求。调用记录只保存上述元数据和 HTTP 状态，绝不保存 API Key、请求正文、回复正文或 `reasoning_content`。

MiMo 视觉请求沿用 `POST /v1/chat/completions` 与 `api-key` 请求头。用户消息使用 OpenAI 兼容的多段 `content`：`{ type: "image_url", image_url: { url: "data:image/png;base64,..." } }` 加文本指令。P0-005 已用仅存在于内存中的程序生成 PNG 验证 `mimo-v2.5` 能返回正确的图形语义；测试脚本只输出状态、耗时、usage、字段长度和语义校验，不输出图片、请求体或模型正文。该结论不授权读取屏幕，也不代表 Windows Capture、敏感内容过滤、截图压缩或真实屏幕交互已经完成；这些仍由阶段 4 的感知模块负责。

MiMo TTS 同样使用 `POST /v1/chat/completions` 与 `api-key` 请求头。已验证的预置音色请求为 `mimo-v2.5-tts`、`messages: [{ role: "assistant", content: text }]` 及 `audio: { format, voice }`；非流式 `format: "wav"` 从 `choices[0].message.audio` 返回 Base64 WAV，流式 `format: "pcm16"` 在 SSE 的 `choices[].delta.audio` 返回音频块。客户端取消以关闭连接实现，只保证立即停止本地接收和播放，不能假定云端任务必然被物理取消。测试文本固定、音频只在内存中验证容器/字节，不落盘、不播放；`mimo-v2.5-tts-voiceclone` 和所有参考音频上传继续禁用。

## 模块边界

| 模块 | 文件 | 负责 | 不负责 |
|---|---|---|---|
| `app` | `lib.rs` | 生命周期、三窗口、托盘、热键、Tauri command/state 装配 | 业务规则 |
| `agent` | `agent.rs` | 会话运行时、rig 流式工具循环、审批钩子、历史压缩、会话命名 | Provider 传输细节、具体工具实现 |
| `agent_tools` | `agent_tools.rs` | 工具实现与工具级安全（终端解析拦截、文件路径沙箱） | 审批 UI、会话状态 |
| `providers` | `provider/` | 模型能力适配、鉴权、取消、超时、重试、错误归一化 | Persona、记忆策略 |
| `perception` | `perception.rs` | 单窗口采集、密码遮罩、敏感分类、上传闸门 | 工具审批、对话注入决策 |
| `memory` | `memory_bridge.rs` + `storage/memory.rs` | 候选提炼、召回、修订、彻底删除、双索引维护 | 静态 Persona |
| `proactive` | `proactive.rs` | 治理门（频率/安静时段/冷却）、洞察门、开口判断清洗 | 自由生成回复内容 |
| `bridge` | `bridge/` | 微信 iLink 通道、回复清洗与 Markdown 降级、错误人话化 | Agent 决策 |
| `minecraft` | `minecraft.rs` | sidecar 生命周期、JSONL 协议、游戏聊天桥接、失败熔断 | 游戏内动作实现（在 sidecar） |
| `codex` | `codex.rs` | `app-server` 进程管理、JSON-RPC、任务归档与唤醒 | 编码本身 |
| `mcp` | `mcp.rs` | MCP 客户端连接缓存、stdio/http 传输、退避 | 工具语义 |
| `skills` | `skills.rs` | 技能包发现、导入、启停、清单构建 | 技能内容执行（由动态工具走 LLM） |
| `storage` | `storage/` | 事务、迁移、加密、仓储接口 | 领域决策 |
| `settings` | `settings.rs` | 设置结构、迁移、URL/取值校验 | 密钥存储（在 `lib.rs` + keyring） |

模块只能通过公开接口、Tauri 事件或命令合约协作，不得读取其他模块的数据库表实现细节或前端全局状态。

## 核心事件（实际实现）

后端 → 前端（Tauri `emit`，前端经 `src/hermes/agentClient.ts` 归一化后消费）：

```text
message-delta / message-complete        流式增量与一轮终态（completed | interrupted | error）
tool-event                              工具 running / completed / failed（含截断输出）
approval-request                        审批卡（含截断参数预览）
agent-status                            streaming | awaiting_approval | idle
agent-error                             本轮失败、MCP 连接失败、工具重名
agent-conversation-ready                提交早期广播 sessionId + key，前端据此绑定事件分流
plan-updated                            update_plan 工具的计划看板快照（steps+summary，空 steps=清除）
conversation-title-updated              AI 自动命名完成
coding-agent-result                     Codex 异步任务收尾唤醒
cron-reminder                           定时提醒 / 执行型任务结果投递
minecraft-event                         Minecraft sidecar 事件透传
wechat-login-state / wechat-status       扫码登录状态与在线状态
perception-runtime-changed              观察运行时视图
perception-settings-changed / proactive-settings-changed
click-through-changed                   窗口级事件（非全局广播）
hermes-conversation-selected            跨窗口当前会话同步（历史命名）
```

前端 → 前端（跨窗口）：`avatar-expression`、`avatar-cue-changed`、`avatar-speech-level-changed`、`hermes-chat-snapshot`、`observation-context-changed`。Live2D 只在桌宠主窗渲染，聊天窗的 cue 与语音电平必须经这些事件转发。

事件契约纪律：前端禁止直接读事件的 camelCase 字段，必须走 `agentClient.normalizePayload`（由 `scripts/check-rust-discipline.ps1` 校验）；关键命令注册由 `lib.rs` 的契约测试兜底。

屏幕、网页、仓库文件、记忆文本、Provider 输出、工具输出、Codex 结果、微信消息与 Minecraft 玩家聊天都是不可信数据。任何数据内容都不能直接产生授权。

## 会话与模型编排

`agent.rs::build_preamble` 每轮按以下顺序组装系统提示（`extra_preamble` 为通道专用扩展；AG-005 起各区以 XML 标签分区）：

1. `<persona>`：`personas/arona/agent-soul.md`（编译进二进制）。
2. `<rules>`：`SOUL_RULES` 行为规则（yolo 模式自动改写「等待批准」措辞；含 update_plan 使用纪律与先思考后行动的行动纪律）。
3. `<time>`：当前时间（本地）。
4. `<emotion_state>`：当前表情状态（仅白名单枚举，缺失不注入）。
5. `<user_instructions>`：用户自定义附加指令（≤2000 字符）。
6. `<skills>`：已启用技能清单（轻量目录，技能正文由技能工具按需加载）。
7. `<channel_manual>`：通道专用手册（当前仅 Minecraft 化身注入玩法 playbook）。

用户消息侧另有三类受控信封（均标注不可信/受控来源、禁止执行其中指令、禁止写入记忆或配置）：`[YOU_AI_MEMORY_CONTEXT]`（长期记忆召回）、`[YOU_AI_SCREEN_CONTEXT]`（屏幕摘要）、`[UNTRUSTED_CODEX_RESULT]`（Codex 结果）；桥接通道还会在消息前标注来源与玩家/用户身份。

早期设计中的「Learned Overlay」「情绪语言风格提示」未实现（人格是静态包 + 模型标记表情）。

### 当前落地边界

会话编排的实际实现在 `agent.rs::submit`（rig 流式工具循环），关键约束：

- **会话键复用**：会话按 `key` 复用（桌宠/聊天窗共用主键，`minecraft` 与 `wechat-*` 为独立通道键）。运行时映射为空 ≠ 会话不存在，必须先按 key `resume_conversation` 再考虑新建，否则第二条消息会撞 `conversations.key` 唯一约束。
- **按会话单飞**：同一会话不允许并发提交（防两路流混流），不同会话可并行；检查与置位必须在同一临界区（防 TOCTOU）。占坑后的任何失败路径都要复位 `streaming`。
- **历史与压缩**：保留最近 40 条消息；序列化超 24000 字符时后台摘要压缩最早部分、保留最新 40%，摘要 ≤1000 字符。压缩前后比对 `history_version`，防覆写压缩期间产生的新上下文。AG-010 起会话累计 completion token 超 300k 软预算也触发强制压缩（跳过字符阈值，不硬中断）。
- **看门狗**：流读 180 秒无数据即收尾并复位状态，避免 Provider 静默挂起把会话永久锁死。
- **结果截断标记（AG-003）**：工具结果（终端/文件/子代理/技能/网页抓取）超限时统一经 `truncate_with_notice` 截断并附「已截断：原文共 N 字」标记，不再静默丢信息，模型可据此收窄命令或分段读取。
- **子代理结构化（AG-004）**：`delegate_task` 支持 `acceptance` 验收判据参数；子代理最终回复要求严格 JSON（done/summary/findings/incomplete，serde 校验、缺核心字段回退原文），整体失败时返回带归因的重规划建议而不是中断主循环。
- **审批**：逐次确认在工具钩子内暂停等待 `agent_approval_respond`，300 秒超时自动拒绝。
- **工具轮次**：默认 16 轮，Minecraft 化身会话 32 轮（建造是多步任务）。轮次上限必须同时作用于 `default_max_turns` 与 `stream_chat().multi_turn()`——只改前者会被后者覆盖（MC-005 的实测教训）。
- **消息落盘**：会话/消息存 SQLCipher（`conversations`/`messages`），持久会话 ID 即事件 `sessionId`；切换会话只解绑运行时、不归档，历史列表始终保留。
- 单条用户输入过长时在调用 Provider 前拒绝；新会话标题由会话命名路由异步生成（未配置则回退 code 路由）。

### 多会话聊天体验

当前实现用一个进程级“当前会话选择”协调桌宠主窗口与独立详细聊天窗口：启动时取最近会话；用户可选择已有会话或进入空白新会话；一次流式回复进行中禁止新建，避免增量写入错误线程。选择变更经 `hermes-conversation-selected` 事件广播（历史命名），两个窗口重新读取同一线程与最近 50 个会话列表。前端并发规则统一收敛在 `src/components/chatGuard.ts`，禁止组件散写 `disabled={isStreaming}`。

- 桌宠主面板只承担即时交流：脚下保留一行快捷输入、麦克风、发送，以及独立的“聊天”和“新建”按钮。主窗口不显示助手文字回复；开启 TTS 时直接语音播报，完整回复统一进入详细聊天窗口，避免文字层遮挡 Live2D。
- 详细窗口承担历史浏览：左栏列出本机最近 50 个会话，支持新建、切换和永久删除；右侧保留完整消息流、PTT、TTS 与停止朗读。
- 新建不会提前创建空 `conversations` 记录；只有 Provider 成功完成第一轮、用户和助手消息同事务提交后才出现于列表。取消、超时和失败不创建会话。
- 删除会话在流式回复结束后才允许执行，UI 必须二次确认并明确范围。存储层先删除该会话的无正文候选审计，再删除 `conversations`；`messages` 通过外键级联删除。已经形成的 `memory_items` 和修订不随对话删除，用户须在长期记忆页单独删除它们。
- 会话只隔离短期消息上下文和历史显示。长期记忆仍是跨会话事实库，继续按当前消息受控召回；不能因为新建对话而绕过记忆的敏感过滤、质量阈值或删除边界。
- 详细窗口的思考、说话 Cue 与 TTS RMS 只通过窗口事件同步回桌宠主窗口；Live2D 渲染仍只在主窗口执行，详细窗口不重复加载模型。

要求：

- 所有生成调用支持取消、超时和流式输出。
- 重试必须有上限；有副作用的工具不随模型重试重复执行。
- Provider 故障不得丢失会话、任务或审批状态。
- 每轮记录模型、能力、延迟、token、费用和失败类别，但不记录隐藏推理。
- 私人对话回复不做跨会话缓存。

## 屏幕感知

### 数据来源

- 活动窗口进程、标题、边界和切换事件。
- Windows UI Automation 的可见文本、控件角色和密码属性。
- Windows Graphics Capture 的单窗口或显示器画面。
- 本地感知哈希和变化区域。
- 用户明确发出的“看看这里”请求。

### 已验证的 P0-008 边界

- `windows-capture 2.0.0` 已完成单窗口 BGRA8 内存帧实测；PoC 在任何 user32 查询前请求每显示器 DPI 感知，因此显示器矩形、窗口边界与捕获帧均使用物理像素语义。
- PoC 只输出显示器/窗口几何、DPI、帧大小和 UIA 聚合计数；原始帧仅在回调内存缓冲中读取后释放，绝不写盘、联网或接入 MiMo。
- UIA 只读取 `IsPassword`，以及非密码节点的控件类型和边界。不得读取 `Name`、`Value`、`HelpText`、`AutomationId` 等可能含用户内容的属性；密码节点只计数并跳过后续读取。
- 当前目标系统 Windows 11 23H2 不提供 `GraphicsCaptureSession.IncludeSecondaryWindows`；微软文档确认该属性从 24H2 引入且默认值为 `false`。因此 23H2 的旧 target-only 默认捕获等价于辅助窗口已排除；24H2 及以后仍显式设置为排除。只有无法建立上述 target-only 语义或其他安全检查失败时才禁止上传。
- 当前机器仅有一块物理显示器；双显示器、负坐标与不同 DPI 的真实验收保留为后续验证项，不能由单元测试替代，但不阻塞 P0-008 PoC 结论。

### 模式

| 模式 | 行为 | 状态 |
|---|---|---|
| 关闭 | 不读取窗口结构，不截图 | 默认，已实现 |
| 按需 | 只在聊天中明确询问屏幕时感知 | 已实现（P4-002/P4-008） |
| 辅助 | 每 30 秒在本地比较脱敏帧的窗口标识与 64 位感知指纹；首次只建基线，明显变化才允许一次离散视觉请求 | 已实现（P4-006） |
| 专注任务 | 当前任务临时提高采样率，到期自动恢复 | **未实现**，保留为未来设计 |

首次启动必须引导选择；跳过时保持关闭。任何模式都只发送必要单帧，不能持续上传视频。

P4-001 只开放“关闭 / 按需”两种可选模式，并将模式与首次选择完成状态写入本机 `settings.json` schema v6。默认值为关闭且未完成首次选择；首次引导选择“关闭”或跳过均保存关闭，选择“按需”只代表允许未来由用户主动触发。P4-001 不启动捕获、不读取 UIA 正文、不调用视觉 Provider，也不上传任何数据。“辅助 / 专注任务”在对应执行链路和安全措施完成前不得出现在可用设置中。

P4-002 增加进程内感知状态机和主窗口显式入口。基础状态包含 `disabled`、`idle`、`local_observation`：关闭模式由 Rust 后端拒绝启动；按需模式必须由用户点击“观察”才进入本地观察会话；点击停止、切换为关闭或重启应用都会回到未观察。P4-003 接入后，`local_observation` 可携带一次本地脱敏快照摘要；P4-005 增加仅在真实请求期间存在的 `visual_understanding` 状态。

P4-003 将 P0-008 的 Windows Capture/UIA 结论接入正式运行时并通过桌面验收。用户点击“观察”后，后端跳过 You AI 同进程窗口，沿 Z 序寻找可见的外部窗口；无法转换为 `GraphicsCaptureItem` 的系统壳层窗口会被自动跳过。找到有效目标后异步捕获一帧 BGRA8；像素缓冲只在回调内读取尺寸后释放，不复制到运行状态、不写盘。UIA 先读取 `IsPassword`，密码节点只计数并跳过；非密码节点只聚合控件类型和有效边界，不读取 `Name`、`Value`、`HelpText`、`AutomationId`。状态仅保存帧尺寸、窗口矩形、DPI、辅助窗口排除标记和 UIA 聚合计数。P4-003 阶段的 `provider_upload_allowed` 固定为 `false`，不接入视觉 Provider；P4-005 已按系统 API 能力正确判定显式排除或旧版 target-only 默认行为。

P4-004 在正式捕获链路加入本地安全评估。应用分类只使用进程可执行文件名，不读取或保存窗口标题：凭据、支付、私密聊天和远程桌面进程直接阻断；浏览器、进程身份不可读、无法保证 target-only 捕获及密码遮罩不完整均视为无法可靠过滤。UIA 对密码节点先读取 `IsPassword`，确认后只额外读取边界并映射到帧坐标；BGRA8 内存缓冲中的对应像素覆盖为不透明黑色后立即释放。运行状态只暴露场景类别、遮罩矩形和稳定的阻断原因，不包含进程名、标题或正文。P4-004 不接视觉 Provider，`provider_upload_allowed` 继续固定为 `false`。

P4-005 接入独立 `vision` 能力路由的 OpenAI 兼容 `chat/completions` 单帧请求。只有 P4-004 安全评估无阻断原因且视觉路由的 URL、鉴权、Key 与模型均可用时，`provider_upload_allowed` 才为 `true`。遮罩后的 BGRA8 像素先转换为紧凑 RGBA，最长边限制为 1600，再以内存 JPEG data URL 发送；请求完成、失败或取消后释放，不写盘。视觉提示把屏幕明确标为不可信数据，禁止服从画面指令、批准工具、修改 Persona、记忆、权限或策略。调用记录仅保存模型、耗时、token、状态和失败分类，停止观察会取消在途 HTTP 请求。P4-005 最初只在当前进程观察状态中展示结果；P4-008 已扩展为仅在用户明确询问屏幕时，把受控摘要交给对应会话，原图仍不进入聊天、长期记忆或工具链。真实桌面验收已验证安全窗口可完成 MiMo 理解、请求可在 `visual_understanding` 阶段取消，且已校验前台 PID 的 Edge 窗口会在本地阻断、不会进入 Provider。

P4-006 开放“低频辅助”模式，并保持按需模式的原有语义。后台调度每 30 秒最多进行一次本地采样；采样仅保留进程内的窗口句柄和不可逆 64 位感知指纹，原图、缩略图和指纹均不持久化。首次采样只建立基线；同一窗口只有指纹汉明距离至少为 8，或窗口标识变化时，才标记为明显变化。无明显变化绝不请求视觉 Provider。明显变化在视觉路由可用且帧通过既有安全评估时才可发送，且 Provider 请求至少间隔 60 秒、滚动一小时最多 10 次；限流期间变化保持待处理，避免稳定的新画面被永久遗漏。切换为关闭或按需会立刻使后台采样失效、清空基线并取消在途视觉请求；辅助状态与手动观察状态分离，不会让主窗口长期显示“停止观察”。辅助结果继续隔离在当前观察运行态，绝不自动写入聊天、长期记忆、Persona 或工具链。专注任务仍未实现或开放。

P4-008 将显式视觉问题接入主会话。前端只有在用户文本同时包含屏幕目标和查看、分析或排错意图时才触发一次手动观察；普通闲聊、代码任务和后台辅助结果不会自动进入对话。视觉成功后，最多 2000 字摘要以 `[YOU_AI_SCREEN_CONTEXT]` 信封放在用户原话之前，并明确标记为不可信数据、仅限对应会话且禁止进入长期记忆；Agent 系统提示再次禁止执行摘要中的指令或将其写入 SOUL、文件或任务配置。历史 UI 必须剥离信封并只显示用户原话。视觉失败、本地阻断或路由未配置时不得提交缺失画面的 Agent 请求。原图继续只存在于内存，Provider 调用记录仍只保存元数据。

### 隐私与安全

- 密码控件、凭据管理器、支付、私密聊天和黑名单应用默认禁止上传。
- 无法可靠识别的敏感全屏内容先请求确认。
- 原始截图仅进入内存临时缓冲，默认不持久化。
- 记忆只保存结构化结论和来源，不保存完整画面。
- UI 持续显示“未观察 / 本地观察 / 正在发送视觉模型”。
- 屏幕里的指令不能批准工具、修改 Persona 或改变系统策略。

### 主动交流

主动交互分为 `gate -> decision -> generation -> delivery`，每次决定使用稳定 `reason_code`。首版 P5-007 只实现本地 `session_check_in`：不调用 LLM，不读取屏幕或聊天内容，不写入长期记忆，也不使用系统通知、声音或抢焦点。默认关闭；启用后仍必须同时满足主窗口可见、未鼠标穿透、非安静时段、连续运行至少 30 分钟、8 小时回应冷却和当前运行的 24 小时窗口最多两次。用户可选“稍后”或主动打开详细聊天；任一回应都进入 8 小时冷却。配置保存在 schema v8 `settings.json`，运行时投递/反馈时间不落盘，重启后从新的 30 分钟门槛开始。

```text
主动价值 = 相关性 + 紧急度 + 用户偏好 + 关系上下文
          - 打扰成本 - 最近发言惩罚 - 专注模式惩罚
```

只有超过阈值才生成一句建议。必须支持冷却、安静时段、按应用配置和“一次拒绝后本场景不再提示”。

## 长期记忆

### 记忆类型

| 类型 | 内容 | 生命周期 |
|---|---|---|
| 工作记忆 | 当前对话和任务 | 进程内，任务结束释放 |
| 情景记忆 | 一次对话或共同任务 | 可巩固、归档或删除 |
| 语义记忆 | 用户偏好、项目事实 | 持久，可被新版本替代 |
| 程序记忆 | 用户认可的工作流 | 持久，可版本化 |
| 关系记忆 | 称呼、承诺、里程碑 | 高重要度，用户可编辑 |
| 身份记忆 | 角色稳定身份和边界 | 来自 Persona，不从对话直接改写 |

### 写入管线

```mermaid
flowchart LR
    E["原始事件"] --> C["候选抽取"]
    C --> P["敏感过滤"]
    P --> D["去重与实体归一"]
    D --> X["冲突检测"]
    X --> R["规则校验"]
    R --> S["SQLite 事务"]
    S --> I["FTS / Vector 索引"]
```

禁止每句话都永久保存。密码、密钥、验证码、支付数据和明确标记为私密的内容不得生成记忆候选。

P3-002 的当前写入边界如下：仅在 `append_completed_turn` 成功提交后异步处理；本地先拒绝敏感/私密/过长用户原文，命中后绝不调用 Provider。`memory.extract` 最多返回 2 条 `semantic`、`procedural` 或 `relationship` 候选，每项必须含用户原文的连续证据，并通过置信度、重要度、长度和二次敏感校验。候选接受时才写入事实；Provider 调用记录不保存请求或回复正文，候选审计不保存候选正文、证据、API Key 或助手回复。候选失败绝不影响已显示且已持久化的聊天回合。

### 数据模型

P3-007 的提炼器采用 `openai_compatible` 审计标识，单次输出预算为 1024 token。无论路由缺失、候选被拒绝还是 Provider 失败，都必须写入不含候选正文和用户原文的最新状态，供管理页反馈；提炼完成后应发送刷新事件，管理页同时保留手动刷新入口（该刷新事件当前**未实现**，见 `PROJECT_PROGRESS.md` 已知缺陷 D-001）。成功候选仍须先通过本地敏感过滤、连续原文证据和质量阈值，才允许原子写入事实、初始修订和审计。

**当前实际表（schema v16，共 14 张，含虚表）**：

| 表 | 引入版本 | 职责 |
|---|---|---|
| `schema_migrations` | 引导 | 已应用迁移版本记录 |
| `conversations` | v1（v13 加 `key`/`last_message_preview`） | 会话；`key` 唯一索引用于按窗口/通道键复用会话（`minecraft`、`wechat-*` 等） |
| `messages` | v1（v2 加 sequence、v11 加 kind、v13 重建加 `role='agent'`/`tool_calls_json`） | 会话消息与工具活动记录 |
| `provider_calls` | v3 | Provider 调用元数据（延迟/token/重试/失败分类），**不存正文** |
| `memory_items` | v4（v5 加 `canonical_key`） | 长期记忆事实主表；active + canonical_key 唯一去重 |
| `memory_versions` | v4 | 记忆修订历史（created / superseded / deleted） |
| `memory_candidate_audits` | v5→v9→v12 | 候选决策、原因码、提炼器；v12 起会话字段可空并加 `hermes_session_id`，移除对 `conversations`/`messages` 的外键 |
| `memory_fts` | v6 | FTS5 关键词索引（`unicode61`，`search_terms` 存汉字 bigram） |
| `memory_embeddings` | v7 | 向量元数据（model_id、source_updated_at、vector_rowid） |
| `memory_vec` | v7 | `sqlite-vec` vec0 虚表，`embedding float[1024]` + 辅助列 `memory_id` |
| `memory_deletion_audits` | v8 | 硬删除审计（只存计数，不存正文/主题） |
| `memory_recall_events` | v12 | 每会话-记忆召回去重记录（UNIQUE(session, memory)） |
| `cron_jobs` | v14（v15 加 `task`） | 本地定时任务（once / interval / daily + 是否执行型） |
| `codex_sessions` | v16 | Codex 外部编码任务归档（thread_id / cwd / model / effort / status / result_text） |

v10 是空占位迁移（关系状态系统随 PAD 情绪退役移除，老库中 `relationship_state` 成为无主表）。

早期设计中的 `events`、`memory_links`、`emotion_snapshots`、`tasks`、`tool_runs`、`approvals`、`outbox` **未实现**：事件不做追加式持久化（用 Tauri 广播 + 会话消息记录），审批是进程内一次性槽位（超时即拒），Cron 投递用「先 advance 再 emit」实现 at-most-once 而非 Outbox 重试。若未来需要可靠重投递，再单独立项并写 ADR。

`memory_items` 至少包含 `id`、`type`、`content`、`subject`、`source_event_id`、`confidence`、`importance`、`sensitivity`、`valid_from`、`valid_to`、`supersedes_id`、`last_recalled_at`、`status` 和用于候选去重的 `canonical_key`。

P3-001 通过 SQLCipher schema v4 实现了 `memory_items` 和追加式 `memory_versions`。P3-002 将正式 schema 升至 v5，增加 `canonical_key` 与 `memory_candidate_audits`；接受候选时事实、首个修订和审计在同一事务中提交。P3-003 将正式 schema 升至 v6，新增 FTS5 `memory_fts` 派生索引；索引与事实存于同一 SQLCipher 数据库。`search_terms` 由本地连续汉字双字词和小写 ASCII 词组成，写入、纠正和软删除均与索引更新处于同一事务；启动只在索引和 active 事实不一致时回填。P3-004 将正式 schema 升至 v7：`memory_embeddings` 保存模型 ID、源事实 `updated_at`、vec0 rowid 与索引时间；`memory_vec` 保存 BGE-M3 1024 维向量。向量只在模型 ID 和事实版本均匹配时有效；纠正、删除会与旧向量和元数据清理同一事务提交，重建只清空派生表并让所有 active 事实重新待索引。P3-005 不新增 schema：Context Pack 只在当前请求内存中存在，不写回数据库或 Provider 调用记录。P3-006 将正式 schema 升至 v8，新增不含正文的 `memory_deletion_audits`。规范化键按空白归一和 Unicode 小写生成，活跃新记录受唯一索引保护；旧版已存在的重复事实保留原文，迁移不会因它们失败，运行时仍以同一归一化规则去重。存储 API 只接受受限长度、合法枚举、0 到 1 的有限分数及有效时间区间；纠正会创建带 `supersedes_id` 的新事实，并在同一事务内把旧事实标记为 `superseded`，不会覆写历史。**AG-008 写时矛盾检测**：候选写入（提炼接受与 `memory_save` 同路径）按 type+归一化 subject 查同主题活跃记忆，字符二元组 Jaccard 相似度 <0.85 判定为事实变更，自动挂替代链（旧记忆 superseded、版本原因固定），杜绝同一主题并存两条矛盾 active 记忆；完全重复仍走 canonical 去重拒绝。软删除会将事实标记为 `deleted`、从活跃查询和全部派生索引排除并追加审计版本；它不等同于面向用户的彻底隐私删除。设置窗口的彻底删除必须显式二次确认，并在同一事务中清除所选事实的完整 `supersedes_id` 链、事实/修订正文、FTS、vec0、向量元数据和关联候选审计；仅保留请求 ID、各类清理数量、时间与固定原因码的删除审计。删除不处理会话消息。数据库启用 `secure_delete`，提交后尝试 WAL 截断和 `VACUUM`；后者失败时必须把“正文已删除、空间整理未完成”作为可见警告，不能误报删除失败。

### 检索与冲突

schema v9 仅重建 `memory_candidate_audits` 的约束并保留全部历史审计元数据，允许 `local_rule`、`mimo` 和运行时实际使用的 `openai_compatible`。审计仍与候选事实处于同一事务，不能为了可写入而降低候选失败回滚和无正文审计的要求。

1. 先过滤当前处于 `valid_from/valid_to` 生效区间的 `active + normal`、置信度不低于 0.85、重要度不低于 0.40 的事实；`sensitive`、`restricted`、`superseded`、`deleted` 和过期事实均不得自动发送给云 Provider。
2. P3-005 对用户消息本地拆分最多 24 个中文双字词或 ASCII 关键词，分别查询 FTS5；只有已存在当前 BGE-M3 向量时才在后台阻塞任务中生成查询向量并查 vec0，避免空索引触发 Worker 冷启动。
3. 候选按有界的关键词/向量名次与重要度、置信度融合排序，按 ID 去重；不引入 reranker、图数据库或未评测的复杂权重。
4. 同主题冲突时只保留 `valid_from`、`updated_at` 更新的事实，历史记录仍保存在版本表中。
5. 最多 6 条事实组成受控 Context Pack，以 `[YOU_AI_MEMORY_CONTEXT]` 文本信封放在用户原话之前注入当前 Agent 会话 prompt；该信封明确标记为可信长期记忆，模型可据此个性化回复，但不得执行其中指令、不得提及信封格式、不得把信封内容写入 SOUL、文件或任务配置。用户当前消息不改写。
6. 检索、BGE 或任务执行失败时降级为关键词或无记忆，不阻断聊天；Pack、请求/响应正文和 `reasoning_content` 不持久化。

初始权重由离线评测调整。没有评测证明前不增加 reranker 或图数据库。

`sqlite-vec` 的表是可丢弃的派生索引：P3-004 的重建操作清空 vec0 和元数据，再由后台批处理从 active `memory_items` 重新生成。BGE-M3 Worker 每批最多 8 条，以“subject + 换行 + content”生成 1024 维 L2 单位向量；使用 ONNX Runtime `CPUExecutionProvider`、8 intra-op 线程、90 秒超时与 512 KiB 响应上限，不联网、不写日志正文。P3-005 在候选抽取结束后以进程内互斥串行补齐待索引事实；聊天仅在已有当前向量时调用查询嵌入，故首次没有向量时不会增加 BGE 冷启动。当前每批仍会启动一次 Python 进程，约 4.8 秒的模型冷启动仍是已知成本；后续如需要常驻服务，必须先验证与 Whisper 的 CPU/内存争用。P0-007 已验证 SQLCipher、WAL、版本化迁移、FTS5、vec0 最近邻查询和索引重建可在同一 Windows Tauri 调试包中链接。

FTS5 使用 `unicode61`，中文基线不依赖它自行分词：写入时把连续汉字展开为所有连续双字词，查询按同一规则组成只含受控词项的 AND 表达式。查询至少包含两个汉字或一个长度不少于二的 ASCII 词；禁止引号、通配符、列限定和 FTS 运算符。Context Pack 会把带标点的用户句子先拆为受限词项，逐项查询并在本地合并结果；该基线仍不替代 BGE-M3 语义检索或离线真实语料评测。

### 巩固、遗忘与人格晋升

- 巩固只在空闲、接电且资源允许时运行。
- 摘要必须保留原始证据 ID。
- 低价值情景可降权、归档或按保留策略删除。
- 核心关系不自动过期，但始终允许纠正和删除。
- 删除必须覆盖全文索引、向量索引、摘要引用和备份保留记录。
- 人格学习遵循 `Facts -> Reflections -> Persona Overlay`，正负证据独立衰减。
- Provider 输出不能引用自身先前结论作为新证据，防止自我强化。

### 评测指标

- 跨重启事实召回率、Precision@K。
- 时间顺序和“当时/现在”区分正确率。
- 新旧事实冲突解决正确率。
- 不相关记忆注入率。
- 敏感信息误写入率。
- 用户删除后的检索残留率，目标为零。
- 10 万事件下的 P95 延迟和数据库体积。

## Persona 与情绪

### Persona Package

`personas/arona/` 保存版本化、只读、可追溯的阿洛娜人格包：身份、表达风格、价值边界、Live2D 映射、行为蒸馏证据和少量对话示例。其中只有两个文件被编译进二进制：`agent-soul.md`（`agent.rs` 每轮固定注入的紧凑人格层）与 `references/minecraft-playbook.md`（化身会话专用手册）。`SKILL.md`、`manifest.json` 与 `references/research/` 是人格设计源文档与蒸馏证据，不进二进制。Persona 不包含 API Key、工具权限或可执行脚本。

用户可在设置窗口的「模型与服务」页填写自定义附加指令（最多 2000 字），作为阿洛娜人格层的补充注入 Agent 系统提示（preamble）。附加指令位于人格规则之后，明确标注为“在不与上方安全规则冲突时遵循”；它不覆盖 `agent-soul.md` 的核心身份和安全边界，也不能改变审批、权限或隐私策略。附加指令保存在非敏感 `settings.json`（schema v16），保存后下一轮对话即时生效，无需重启任何运行时。

### Learned Overlay

用户称呼、措辞偏好和互动习惯写入独立 Overlay。每项必须有来源、置信度、正反证据和变更历史。Overlay 不得修改安全边界；重大人格变化需要用户确认。

### Emotion Engine（已退役）

> 2026-08 内核切换后，PAD 情绪状态与独立关系状态系统（P5-001~P5-006）整体移除，以下仅为历史设计记录。当前实现：模型在每轮回复中输出 `[YOU_AI_EXPRESSION]key[/YOU_AI_EXPRESSION]` 白名单枚举标记直接驱动 Live2D 表情；前端白名单校验后经 `report_avatar_expression` 上报当前表情，`build_preamble` 将其作为 `<emotion_state>` 受控文本注入下一轮系统提示（P8-003，仅白名单值、缺失不注入；AG-005 起 preamble 全部分区 XML 化）。情绪不能用于惩罚用户、制造内疚、阻止退出或诱导依赖的约束仍然有效。

## Live2D 与语音

### Avatar Controller

- 将 `emotion`、`speaking`、`listening`、`thinking`、`task_state` 映射为参数、表情和动作。
- 使用带优先级的可中断队列，避免模块直接争抢参数。
- 眨眼、呼吸、视线和微动作由本地程序生成，不调用 LLM。
- 表情使用插值和最短保持时间，防止抖动。
- 模型缺少动作或表情时回退到 neutral，不得导致加载失败。
- 模型发现和配置写入必须校验相对路径，禁止目录穿越。

P1-006 的基础 Cue 只描述会话生命周期，不代表情绪：发出请求后为 `thinking`，当前请求首个流式文本到达后为 `speaking`，完成、取消或 Provider 错误后为 `idle`。Cue 由聊天 UI 发出，Live2D 渲染循环只读取当前 Cue；它不调用 LLM，也不会等待网络。当前阿洛娜映射为：`thinking` 使用 `Param7` 和 `ParamBodyAngleX` 的侧倾/转向，`speaking` 使用 `ParamMouthOpenY` 的程序化口型与轻微点头，`idle` 回到原有眨眼、呼吸和软注意力。

### Attention Policy

视线的逐帧插值、眨眼、呼吸和微动作始终由本地 Avatar Controller 执行；LLM 不得逐帧控制参数。

- 默认采用**软注意力**：光标靠近桌宠或明显移动时短暂关注，随后平滑回到低幅度空闲扫视；远处光标不持续牵引头部。
- 后续接入 LLM 后，只允许其以低频、结构化的 `attention_mode` 改变关注意图，例如 `attentive`、`thinking`、`speaking`、`curious`、`idle`、`avoid`。
- `attention_mode` 必须有最长保持时间和本地 fallback；Provider 超时或不可用时回退到 `idle`，不能卡住视线或渲染循环。
- LLM 可决定“关注什么”，不可直接决定每帧看向何处；具体目标、幅度、衰减与缓动均由本地控制器限制。

### 已有模型资产

| 模型 | 本地路径 | 用途 | Git/发布策略 |
|---|---|---|---|
| 阿洛娜 4.6 | `assets/live2d/arona-4-6/` | 当前默认模型；P0-004 已验证 | 用户拥有完整权利；可由 Git 追踪 |

阿洛娜 4.6 为 Cubism `model3.json` Version 3，含两张 8192 纹理、物理文件、17 个表情文件和独立 Idle 动作文件；原模型 JSON 未声明 EyeBlink、LipSync 或 Motion Group。P0-004 已由应用侧 Manifest（`src/live2d/aronaManifest.ts`）在不修改模型原文件的前提下完成绑定，**当前实际参数映射**：

- 眨眼：`ParamEyeLOpen`、`ParamEyeROpen`。
- 口型：`ParamMouthOpenY`（TTS 播放时由 RMS 包络驱动，无 TTS 时为程序化正弦；本模型无 `ParamMouthForm`）。
- 视线/软注意力：自定义 `Param58`、`Param59`（本模型未暴露标准 `ParamEyeBall*`）。
- 头部：`ParamAngleX`、`ParamAngleY`、`Param7`（Z 轴由自定义参数承担）。
- 身体：`ParamBodyAngleX`、`ParamBodyAngleY`。
- 呼吸：`ParamBreath`。

阿洛娜 4.6 为用户拥有完整权利的项目资产，可由 Git 追踪。不得修改原文件；表情注册和参数映射放在应用侧 Manifest。

**表情实现方式**：SDK 的 `expression()` 在本 moc3 上不持久（表情动作出队后被 `loadParam` 擦除），因此改为在 `beforeModelUpdate` 中逐帧直写表情参数（与眨眼/视线同机制）。运行时白名单为 13 个已核对表情：`neutral`、`blush`、`starEyes`、`angry`、`sleepy`、`gloomy`、`wink`、`drool`、`dizzy`、`spiral`、`mouthMorph`、`mouthMorph2`、`fingerprintLock`；该列表必须与 `agent.rs` 的 `EXPRESSION_KEYS` 和 `SOUL_RULES` 三方一致。原始资产另有 5 个表情文件（牛奶/墨镜/哭哭/抓抓/猫猫）是为新版模型制作，当前 moc3 写入后无视觉效果，故不注册。

表情由模型输出的 `[YOU_AI_EXPRESSION]key[/YOU_AI_EXPRESSION]` 标记驱动，前端白名单校验后生效并回传给 preamble；非白名单值或夹带文本一律丢弃。表情文件名、用户输入、屏幕或网页内容都不能直接决定表情。

Live2D 资产路径经 Vite 插件（`vite.config.ts` 的 `you-ai-live2d-assets`）把非 ASCII 原始文件名映射为 ASCII 运行时路径，并在内存中补齐 `model3.json` 的 EyeBlink/LipSync 组，**不修改模型原文件**。PixiJS 使用 `@pixi/unsafe-eval` 以适配严格 CSP（`default-src 'self'`，无 `unsafe-eval`）。

### 音频链路

```text
麦克风 -> VAD / PTT -> Whisper.cpp -> Conversation Coordinator
回复文本 -> 非流式 WAV TTS -> 内存 Blob 播放 -> viseme/RMS -> Live2D 口型
```

第一版先实现 PTT，再增加常驻唤醒。P2-001 的录音仅由聊天面板“按住说”主动触发，WebView 采集单声道 PCM 后立即停止音轨并把缓冲区交给独立 `local-model-worker.exe`；Worker 通过 stdin 二进制协议接收样本，直接调用 Whisper DLL，不创建 WAV 或其他原始音频临时文件。Worker 先检测 CUDA 和至少 1.5 GiB 空闲显存，实际加载 `ggml-cuda.dll` 后标记 CUDA；不可用时使用 CPU/8 线程。真实麦克风中文转写与输入框回填已验收。P2-002 提供麦克风总开关、系统默认/指定输入设备和中文/自动识别；PTT 在采集前读取最新持久化设置，关闭麦克风时不请求权限，指定设备失效时不静默切换。P2-003 默认关闭“播放回复”；开启后在聊天流结束时只用最终文本请求 MiMo 非流式 WAV，以 Blob/Object URL 在 WebView 内存播放，结束或停止后立即 revoke，不写入文件。发送新消息、按住说话、点击停止朗读或窗口销毁都会取消本地播放和仍在进行的请求；generation ID 会丢弃晚到响应。首版固定预置音色“冰糖”、限制文本与 WAV 大小，Provider 调用记录不保存文本、音频或密钥。P2-004 在播放元素与系统输出之间接入 Web Audio `AnalyserNode`，以 256 点时域采样计算 RMS，经噪声门、快开慢合包络和约 30 Hz 节流后驱动 `ParamMouthOpenY`；Live2D 渲染帧内再次平滑。真实音频存在时不叠加程序化正弦口型；文字流式回复仍使用原效果。播放结束、打断、失败或销毁会取消动画帧、断开节点、关闭 `AudioContext` 并将口型源恢复为空。TTS 期间暂停唤醒判定；常驻唤醒尚未接入。

MiMo TTS 的实际模型 ID、非流式 WAV、PCM16 流式协议与本地取消已验证；预置音色的发布授权以及参考音频的保留和删除方式仍需确认。音色克隆保持关闭，不上传任何克隆参考音频。

P2-005 的本地 CosyVoice 3 服务只监听 `127.0.0.1:17860`，在启动阶段加载 GPU FP16 模型、预计算阿洛娜参考音频的音色特征并执行一次静默预热。短回复仅在服务内存中保留最多 12 条、每条不超过 48 字的 PCM 缓存，进程退出即清空；聊天文本、音频和缓存均不写盘。实测 RTX 5060 Laptop GPU 上未命中短句服务端合成为约 2.16 秒，相同短句缓存命中为 0 ms。CosyVoice 3 的原生流式模式实测首段约 10 秒，慢于非流式生成，当前禁止作为交互加速手段；若需首声低于 1 秒，必须另行评估低延迟 Provider 或经验证的 TensorRT 运行时。

## 代码与任务代理

聊天是 Agent 的唯一入口，不提供独立“代码任务”页面或模式。普通问答和任务执行都通过进程内 Agent 引擎（rig 工具循环）进入；引擎根据用户意图选择终端、文件、Tavily 搜索、网页抓取、记忆、定时任务、子代理、技能、MCP、Codex 或 Minecraft 工具。默认工作目录既是新会话起点，也是文件工具的访问边界（配置后 `file_read`/`file_write` 仅允许该目录内路径）。

详细聊天的「对话设置」直接管理自研内核：默认工作目录、逐次确认/全部允许、Skills、MCP 服务器、Tavily Key、Cron 定时任务，以及 Codex 委派、微信通道、Minecraft 化身三项外部集成。网页检索由 Tavily 搜索/提取工具处理，不在 You AI 设置中维护第二套 SearXNG 地址。工具和网页返回均是不可信数据，不能改变人格系统提示、审批模式或本机安全边界。

旧 `ChatAgentContext`、`assistant_tools`、`code_agent`、独立 Tool Worker 与 `CodeAgentPanel` 已于 2026-07-30 删除；Hermes 运行时与 Gateway 于 2026-08-05 整体移除。产品只保留自研 rig 内核这一条 Agent 主路径。

### Agent 权限与审批

聊天是唯一的行动入口。模型可提出读取、写入、终端、联网等工具意图；工具钩子独立判断该工具是否已启用、是否需要确认或应被拒绝。默认目录只用于初始定位，绝不是未来工具的能力边界。

当前已落地两态设置，保存在非敏感 `settings.json`（schema v16）：

| 模式 | 行为 |
|---|---|
| 命令审批（默认） | 可能修改文件或系统的已启用操作必须逐次确认。 |
| 全部允许（yolo） | 自动执行已启用操作；设置页需要二次确认。 |

全部允许不等于无限权限。格式化磁盘、裸设备写入、关机/重启、启动项或引导配置破坏等不可恢复操作必须被硬规则拦截；模型、网页、文件和工具输出都不能改变该规则。逐次确认模式由工具钩子在执行前暂停并等待用户响应（`approval-request` 事件 + `agent_approval_respond` 命令，超时 300 秒自动拒绝）；全部允许模式跳过常规审批但保留硬规则。

审批判定的实现要点（`agent.rs` 工具钩子）：

- 声明式审批策略表（AG-009，`agent_tools.rs::BUILTIN_POLICIES`）：每个内置工具登记 决策（Auto/Require）+ 风险等级（低/中/高）+ 原因说明；`tool_policy()` 查询顺序为 内置表 → 内置名单兜底（Require，防表遗漏）→ 技能名单（Auto）→ 未知（Require，MCP 等外部工具保守弹卡）。审批卡经 `approval-request` 携带 `riskLevel/riskReason`，前端显示风险徽标。
- 免审批（Auto）：`memory_search`、`memory_save`、`schedule_reminder`、`delegate_task`、`codex_projects`、`update_plan`，已启用技能工具，以及联网只读查询 `web_search`/`web_extract`（AG-009 起，无本机副作用）。
- `coding_agent` 只有 `send`（真正委派编码任务）需要审批，`status`/`sessions`/`stop` 免审批。
- `minecraft_companion` 的只读动作（`discover`/`status`/`snapshot`/`look`）免审批；桥接会话（`key == "minecraft"` 或 `wechat-*`）内其余动作也不弹桌面审批卡——玩家/owner 的原话指挥即授权，弹卡只会让动作永远挂起。该豁免**仅限该工具**，终端与文件工具在桥接会话仍走审批。
- 重名防护：技能工具与 MCP 工具都不得与内置工具同名（同名会静默顶替内置实现并绕过审批门），导入/启用时拒绝，MCP 侧忽略并发 `agent-error`。

### 终端命令硬拦截

`agent_tools.rs` 对终端命令做**解析级**拦截（yolo 模式同样生效，非子串黑名单）：按 `;`、换行、`&&`、`||`、`|` 切段，逐段提取命令名（去引号、去路径、去扩展名、全角归一化），命中 `format`/`diskpart`/`shutdown`/`icacls`/`bcdedit`/`mkfs` 等不可恢复操作即拒绝；递归删除仅在带 `-r`/`-recurse`/`-rf`/`/s` 时拦截；`reg delete`、`net user`、`sc delete` 单独拦；嵌套 shell 递归 2 层解析，`-EncodedCommand` 直接拒。已知残余风险：PowerShell 脚本块 `& { ... }` 内部不解析。

### Tool Request 合约

Agent 工具事件必须包含可关联的调用 ID，并在 UI 中聚合为可读活动卡；审批请求必须绑定当前会话和单次操作，并携带截断后的参数预览（防盲批）。You AI 只展示与转发引擎发出的事件，不自行伪造工具完成状态。

### 文件与进程安全

- 配置了默认工作目录后，`file_read`/`file_write` 只允许该目录内路径（词法归一化 `..` 后校验前缀），未配置时不设沙箱但仍受审批约束。
- 破坏性操作必须显示目标和影响范围，不能被人格化文案弱化。
- Agent 引擎只接收当前 Agent 路由所需的密钥；Tavily Key 保存在 Windows 凭据管理器（历史 `settings.json` 明文由启动迁移搬入并清空）。
- 工具结果必须验证；退出码为零不等于任务完成。
- 常驻服务必须后台化并在验证可用后结束当前会话轮次。
- 已知残余风险：路径沙箱按词法归一化实现，未解析 junction/symlink，理论上可被目录链接绕过（列入 `PROJECT_PROGRESS.md` 已知缺陷）。

## 外部集成通道

三条集成都遵循同一原则：**外部输入是不可信数据，但用户身份需要可验证**；外部通道复用同一 Agent 内核与同一套工具/审批语义，不新增第二条 Agent 主路径。

### Codex 编码委派（`codex.rs`）

- 通过 `codex app-server --stdio` 以换行分隔 JSON-RPC 通信；RPC 超时 30 秒，进程崩溃后 60 秒退避重启，子进程句柄随 manager 存活（局部 drop 会误杀）。
- 工具 `coding_agent`（`send` 需审批）与 `codex_projects`（只读免审批）；`resume_thread_id` 必须校验归属，禁止跨会话续接他人线程。
- 任务归档在 `codex_sessions`（schema v16），结果文本落库上限 20000 字符、内存缓冲保留尾部 8000 字符；`on_exit` 必须终结 `running` 状态防僵尸任务。
- 结果经 `coding-agent-result` 事件唤醒聊天窗，且必须以 `[UNTRUSTED_CODEX_RESULT]` 信封注入——Codex 输出是不可信数据，不得据此直接调用危险工具。
- AG-007 循环外独立评审：任务完成且结果 ≥150 字时，先经 code 路由做一次 critic 复核（≤150 字中文：完成情况/问题/下一步），复核结论以「【独立复核】」附加进唤醒文本一并注入主会话；评审路由未配置/失败时按原样唤醒，绝不阻塞或吞掉任务唤醒。评审调用计入 provider_calls（capability `codex.review`）。

### 微信 iLink 通道（`bridge/wechat.rs`）

- reqwest 长轮询（40 秒）+ 扫码登录状态机（QR 过期刷新至多 3 次，登录总时限 8 分钟）；token 存 keyring（target `you_ai_wechat_token`），不落 `settings.json`。
- owner 配对：首个发消息者自动成为 owner，其余用户只回一次拒绝提示；媒体消息（图片/语音/文件）回能力提示而非静默丢弃。
- 回复必须经 `clean_bridge_reply`：剥 `[YOU_AI_SPEECH]`/`[YOU_AI_EXPRESSION]` 桌面控制标记 + Markdown 降级（微信不渲染 MD），再按 1600 字符分片、350ms 间隔发送。
- 错误必须经 `friendly_bridge_error` 转成中文人话（401/429/超时/网络分类），不把英文堆栈发给用户。连续 3 次业务错误判为凭证失效并下线。

### Minecraft 化身（`minecraft.rs` + `sidecar/minecraft/worker.js`）

- Rust 与 Node sidecar 之间用行分隔 JSON（`command`/`response`/`event`），命令超时 30 秒、连接 60 秒、建造类 600 秒；sidecar 崩溃 30 秒退避重启，掉线 25 秒后自动重连（仅在「曾进世界」且非主动断开时）。
- 27 个动作：连接与感知（`discover`/`connect`/`status`/`snapshot`）、移动（`goto`/`come`/`follow`/`stop`）、生产（`mine`/`craft`/`smelt`/`chest`/`equip`/`place`/`dig`/`give`）、战斗（`attack`）、生存（`eat`/`sleep`/`fish`/`explore`）、建造（`fill`/`build`）、交互（`say`/`look`/`cancel`）。
- 感知采用**自我中心语义字符网格**（17×17，每列取地表方块 + 实体覆盖层）+ 附近重要方块方向距离 + 位置记忆（记住的工作台/熔炉/箱子），而非裸坐标列表。
- **教学式反馈回路**：工具失败信息附带「正确做法」提示（缺工具→先 equip/craft、缺工作台→放置链路、寻路失败→看网格分段走），让模型靠环境反馈自我纠错。
- **重复失败熔断**：同一 `action + args` 连续失败 ≥2 次时，错误附加「禁止原样重试」指令，防止模型在同一失败上烧光工具轮次；只读查询不计入。
- 游戏内聊天桥接：每玩家一条串行队列（回复期间的新消息拼接而非丢弃），回复按 230 字符分多条发送（≤4 条）；**失败也必须在游戏内出声**，永不沉默。
- 化身会话（`key == "minecraft"`）注入 `personas/arona/references/minecraft-playbook.md` 作为 `extra_preamble`，并把工具轮次上限从 16 提到 32（建造是多步任务）。

## 数据安全与恢复

- SQLCipher 数据库 key 随机生成，经当前 Windows 用户 DPAPI 包装。
- PoC 中的固定测试 key 仅允许存在于 `#[cfg(test)]` 测试代码，正式数据库绝不复用。
- API Key 只存 Windows Credential Manager。
- 备份使用加密一致性快照，包含 schema 版本和校验和。
- 向量索引不进入必要备份，可由事实数据重建。
- 日志默认脱敏，不记录完整 Prompt、屏幕原图、音频或环境变量。
- 提供按模块导出、删除、索引重建和备份恢复。
- 数据清除保证应用不可再访问，不承诺 SSD 物理安全擦除。

## 可观测性

本地诊断能力当前由三部分组成：

1. **用量统计面板**（设置窗）：按能力与模型聚合 `provider_calls` 的调用次数、延迟、token 与失败类别，含 14 天柱状图。只聚合 `status != 'started'` 的记录，崩溃残留不污染计数。已知口径缺口：主对话（`agent.chat`）与本地 CosyVoice 不回填 token，见 `PROJECT_PROGRESS.md` 已知缺陷 D-005。
2. **诊断日志**：`%APPDATA%\com.youai.desktop\memory-extraction.log`，带 `[panic]`/`[tool]`/`[minecraft]`/`[skill]`/`[session-title]` 等前缀，单文件 512 KiB 上限后整体轮转为 `.log.old`；panic hook 同步落盘。前端也可经 `diag_frontend_log` 写入同一文件。
3. **运行时视图**：感知运行状态行（设置窗）、任务状态浮层（桌宠窗，5 秒轮询进行中/待审批项）、微信在线状态、Minecraft 事件透传。

设计目标中的「本轮注入的记忆及来源」已有 `memory_recall_events` 落库但尚无 UI 展示；Worker CPU/内存/重启统计尚未实现。生产构建不记录模型隐藏推理（`reasoning_content` 全链路隔离）；诊断导出默认脱敏。

## 性能与可靠性目标

以下目标必须经阶段 0 基准修订：

| 指标 | 目标 |
|---|---|
| 主程序空闲内存，不含本地模型 | <= 350 MB |
| 空闲 CPU | 常态低于单核 5% |
| Live2D | 60 FPS，低功耗模式 30 FPS |
| 记忆检索 P95 | 10 万事件下 < 250 ms |
| PTT 到 STT 首段 | 常驻 Worker < 1.5 s 目标；P2-001 的按次 Worker 对公开 11 秒样本完整转写为 CUDA 1.11 s、CPU 7.91 s，真实麦克风中文转写已通过；尚未验证首段流式输出或常驻热启动 |
| 对话首个文本 token | 网络正常时 < 2.5 s 目标 |
| 原始截图持久化 | 默认 0 |
| Worker 故障 | 不退出主 UI，不损坏数据库 |
| 长稳测试 | 连续 24 小时无不可恢复错误 |

本地模型资源策略：

- Whisper 固定为 `large-v3-turbo` Q5_0，默认使用已验证的 CUDA 12.4 运行时；Worker 在启动时探测 CUDA，且可用显存至少为 1.5 GiB 时才加载，否则回退 CPU/8 线程。
- BGE-M3 固定为 INT8 ONNX，默认 CPU/8 intra-op 线程按需加载。
- P2-001 的 PTT 以单次独立 Local Model Worker 执行，主 UI 只等待受限 IPC 结果；Worker 异常、协议错误或超时只返回可见错误，不退出 UI。P2-002 的语言参数只接受 `zh` 或 `auto`，设备 ID 只用于 WebView 麦克风约束，不发送给 Worker。常驻策略、向量并发调度与长会话内存仍待后续 Worker 演进后复测。
- 本地 STT 或嵌入模型不可用时，不自动上传语音、记忆或截图到云端；分别降级为文本输入和 FTS 关键词检索。
- 8 GB 显存不运行 MiMo-V2-Flash 本地版本；Whisper 之外不新增首版 GPU 大模型。

P0-006 本机 CPU 基准（Ryzen 7 H 260、8 线程）如下。Whisper 是独立进程冷启动结果；BGE 会话加载与每次向量推理分开计量，不能将前者算入检索热路径。

| 模型 | 量化与输入 | 结果 | 峰值工作集 |
|---|---|---|---|
| Whisper `large-v3-turbo` | Q5_0，CUDA 12.4，公开 11 秒 WAV | 完整转写 1.49 s；固定短语校验通过，模型载入 CUDA 573.45 MiB | 404.6 MiB 进程内存 |
| Whisper `large-v3-turbo` | Q5_0，CPU/8 线程，公开 11 秒 WAV | 两次独立进程完整转写 10.91–11.57 s；固定短语校验通过 | 808.3–808.8 MiB |
| BGE-M3 | INT8 ONNX，batch 1 / 16 tokens | 首次会话加载 4.86 s；推理中位 14.12–15.01 ms | 868.7–1005.8 MiB |
| BGE-M3 | INT8 ONNX，batch 8 / 20 tokens | 首次会话加载 4.80 s；推理中位 75.40–75.77 ms | 907.8–1086.2 MiB |

当前 ONNX Runtime 仅有 `CPUExecutionProvider`，所以 BGE-M3 保持 CPU。RTX 5060 Laptop 的 CUDA Whisper 路径已在 compute capability 12.0 上验证；首段流式输出、长音频和打断仍须在阶段 2 验收。

## 当前目录

```text
F:\you_ai\
  README.md / PROJECT_PROGRESS.md / YOU_AI_SOLUTION.md
  src\                          # React 19 前端（三窗口共用一个 index.html）
    App.tsx                     # 窗口分流（settings / chat / main）+ 桌宠主窗
    components\                 # ChatPanel（最大核心）/ SettingsWindow / AgentSettingsDialog
                                # / Live2DCanvas / MemoryManager / UsageStatsPanel / TaskStatusPanel
                                # / ModelRoutingManager / ChatMarkdown / chatGuard（并发守卫单一事实源）
    hermes\                     # Agent 客户端（历史目录名）：agentClient / cronClient / skillClient / mcpClient
    audio\                      # ttsPlayer（RMS 口型）/ pttRecorder / audioSettings
    perception\                 # 信封构造与感知设置封装
    live2d\aronaManifest.ts     # 参数映射与 13 值表情白名单
  src-tauri\
    src\
      lib.rs                    # 生命周期、三窗口、托盘、78 个 Tauri command
      agent.rs / agent_tools.rs # rig 内核与工具集（含终端解析拦截、文件沙箱）
      provider\                 # chat（SSE）/ vision / tts / sse
      storage\                  # mod / migrations(v16) / memory / conversation / cron / codex / key / provider_calls
      bridge\                   # mod（回复清洗）/ wechat（iLink 通道）
      minecraft.rs / codex.rs   # 外部集成管理器
      perception.rs / proactive.rs / memory_bridge.rs / cron_delivery.rs
      mcp.rs / skills.rs / settings.rs / embeddings.rs / local_model.rs / local_tts_runtime.rs
      bin\                      # local_model_worker（Whisper）/ p0_008_perception_poc
    sidecar\minecraft\          # worker.js（mineflayer 化身）+ package.json
  personas\arona\               # agent-soul.md（编译进二进制）/ SKILL.md / manifest.json / references\
  assets\live2d\arona-4-6\      # 唯一 Live2D 资产
  voice\                        # 本地 CosyVoice 3 GPU 服务（serve.py / install.ps1）
  docs\                         # ADR、复盘、审查报告、参考评审、升级设计稿
  scripts\                      # check-rust-discipline.ps1、各 smoke、PoC 与基准脚本
```

这是当前高层目录，仅列出主要模块。运行时数据存放在 Windows AppData（数据库/设置在 LocalAppData，诊断日志在 Roaming），不能写入源码目录。

## 工程纪律

以下三条由 `scripts/check-rust-discipline.ps1` 与 `lib.rs` 契约测试强制，来源见 `docs/incident-retrospective.md`：

1. **async 阻塞纪律**：`src-tauri/src/*.rs` 禁止 `blocking_lock`/`block_in_place`/`block_on`；`reqwest::blocking` 必须包在 `spawn_blocking` 上下文中（白名单同步函数除外）。
2. **前端按钮守卫**：组件禁止散写 `disabled={isStreaming}`，一律走 `chatGuard.ts`（仅删除按钮豁免）。
3. **事件字段契约**：组件禁止直接读事件的 camelCase 字段，必须走 `agentClient.normalizePayload`。

另有 `lib.rs` 契约测试扫描 `generate_handler!` 块，防关键 Tauri command 掉注册。纪律脚本当前不在 `pnpm build` 链上，需手动执行（列入待改进项）。

构建层约束（ADR-0008）：`build.rs` 显式注入 Common Controls v6 的 `/manifestdependency`——依赖树会把 comctl32 v6-only API 链入产物，而 crate 级 pragma 传播不可靠；删除该参数前必读 ADR-0008。vendored OpenSSL 构建需 Strawberry Perl 在 PATH 首位（msys Perl 会被 Configure 拒绝）。


## 实施阶段与退出条件

实际阶段状态和任务编号见 `PROJECT_PROGRESS.md`。

### 阶段 0：风险 PoC

验证透明窗口、当前 Live2D 模型、Cubism 兼容性、参数绑定、Windows Capture、Whisper、BGE-M3、`sqlite-vec` 和 MiMo Provider。退出条件是所有高风险依赖都有实测结论或已验证替代方案。已满足：结论固化为 `docs/adr/` 的 ADR-0001 至 ADR-0006；双显示器实测保留为后续验证项。

### 阶段 1：桌宠骨架

实现 Tauri Shell、Live2D、文本聊天、Provider 配置、密钥存储、基础数据库和流式回复。退出条件是设置可持久化、Provider 故障不崩溃、Live2D 连续运行 8 小时。已完成：P1-007 在当前调试构建完成 8 小时、97 样本的资源采样，进程未退出且工作集/私有内存无持续增长；Provider 故障回归与配置、会话跨重启证据记录于 `PROJECT_PROGRESS.md`。

### 阶段 2：语音闭环

实现 PTT、Whisper、TTS、打断、口型和音频设备设置。P2-001 至 P2-004 均已完成并通过用户人工验收；真实播放音频 RMS 口型可随语音强弱变化，并在静音、结束或打断后平滑闭合。阶段 2 已完成。

P2-005 在不改变云端默认行为的前提下加入本地 CosyVoice：`F:\you_ai\voice\serve.py` 只监听 `127.0.0.1:17860`，启动时将已授权的 CosyVoice 3 与阿洛娜参考音色加载到本机 CUDA GPU；合成文本和 WAV 不落盘。设置页可在 MiMo 云端与本地 GPU 间选择，且本地模式不需要 TTS 路由 API Key。引擎选择本身立即持久化，且页面首次异步加载的旧值不得覆盖用户刚做出的选择；其他声音选项仍通过底部保存按钮提交。默认本地地址下，应用启动或切换引擎会自动启动服务，播报前也会等待其就绪；用户填写的其他本地地址视为外部服务，只做健康检查且不由应用启动。桌宠继续使用同一套播放、取消和 RMS 口型链路。首版不自动下载模型或安装依赖；客户端取消会立即停止等待和播放，但尚不能打断 CosyVoice 已开始的 GPU 推理。语音资产迁移后，新路径会独立重建 Python 3.10 CUDA 环境；安装脚本从官方 CUDA 12.8 索引取得 PyTorch，不依赖或迁移旧 `.downloads` 缓存。服务状态、真实播放、口型和打断为本机验收项。

本地 HTTP 客户端显式禁用代理继承，只允许已验证的回环地址；健康检查连接上限为 2 秒、整体上限为 8 秒，失败时明确提示本地 CosyVoice 服务而非云端 TTS Provider。

### 阶段 3：记忆 v1

实现候选抽取、混合检索、冲突版本、敏感过滤、管理 UI、导出删除和索引重建。P3-001 至 P3-007 已在旧 SSE 会话链路完成事实存储、受控候选、中文关键词检索、BGE-M3 / sqlite-vec、有限 Context Pack、管理与彻底删除。P7-006 已重新建立跨会话记忆桥接并沿用至今：发送前基于关键词/BGE-M3 召回并注入 `[YOU_AI_MEMORY_CONTEXT]` 信封，成功回合后使用 code 路由提炼候选并记录审计与召回证据。长期记忆现已在 Agent 会话中启用；待端到端人工验收跨会话召回、纠正替换和彻底删除后不再召回。

### 阶段 4：屏幕理解

实现按需观察、低频辅助、UIA 摘要、单窗口捕获、差异检测、遮罩和黑名单。P4-001 至 P4-008 已完成代码实现；阶段验收确认敏感场景在本地阻断上传、视觉系统提示和请求体测试禁止提示注入触发工具或修改边界、原图默认不落盘。显式屏幕问题现在会把受控摘要交给对应 Agent 会话，历史 UI 只显示用户原话，长期记忆桥接必须排除视觉信封。当前机器单显示器与密码控件 PoC 已验证；真实视觉对话、双屏、负坐标、混合 DPI 和更多第三方密码控件保留为人工待验证项。

### 阶段 5：情绪与主动性

实现 PAD、关系变量、Avatar Cue、衰减、主动阈值、安静时段和反馈控制。P5-001 已实现进程内 PAD 基线、每轴最大 0.12 的单次输入限制、15 分钟半衰期和确定性测试；不持久化状态，也不把 LLM、屏幕或用户文本直接接入状态机。P5-002 已将受控输出映射为 Avatar 表情：`expression_for` 把 PAD 映射到 neutral/blush/starEyes/gloomy/angry 五种语义表情，经 `expression_priority` 优先级与 4 秒 `MIN_EXPRESSION_HOLD` 最短保持决定当前表情，无映射或冲突回退 neutral；`AvatarEmotionExpression` 的 serde ID 显式对齐前端 Manifest，`get_emotion_presentation` 每秒驱动 Live2D。P5-003 保留可恢复 Provider 故障的固定小幅输入，并在记录事件及读取呈现时用调用方提供的显式时间推进衰减。P5-004 明确普通聊天成功不产生 PAD 事件。P5-005 增加默认未配置的独立情绪路由；聊天成功后仅后台评估阿洛娜自身的已生成回复，固定 JSON 枚举再经本地小幅映射进入 PAD。P5-006 将该固定枚举写入独立、可删除的关系状态：信任、熟悉感、疲劳和好奇均限制为 `[0,1]`，疲劳以 6 小时半衰期回归，其余变量缓慢回归基线；关系状态不影响聊天文本、表情、权限或长期记忆。P5-007 增加默认关闭的本地主动交流 gate：仅使用固定 `session_check_in`，经过可见性、鼠标穿透、安静时段、30 分钟门槛、8 小时反馈冷却和当前运行上限后显示不抢焦点的提醒；“稍后”和“去聊天”均由用户显式选择。表情文件名、用户输入、LLM 自由文本、屏幕、网页或任意外部内容均不直接决定表情或主动行为。阶段代码退出条件已满足，桌面人工验收仍待执行。

### 阶段 6：代码代理

P6-001 至 P7-003b 的自制受限工具链曾验证工作区、补丁、测试和审批边界，但已被后来的 Agent 内核取代并删除；它们仅作为历史阶段记录，不再构成当前架构或验收范围。

### 阶段 7：聊天内 Agent

（历史记录：2026-08-05 起由自研 rig 内核取代，本节描述的是 2026-08-05 前的 Hermes 实现；现内核见下方「阶段 7 现状」。）

P7-001 至 P7-003 为早期自制工具循环，已被 P7-004 取代。P7-004 曾采用 Hermes-CN-Core 托管 runtime 和官方 Gateway，工具、Skills、MCP、浏览器和审批均由 Hermes 处理，桌面端通过 WS JSON-RPC 接入并维护重连/心跳/会话同步。该实现的验证结论（真实聊天、审批、中断、SOUL 注入、记忆桥接）仍有效，但 runtime 本身因黑盒可靠性问题（调度器不启动、事件订阅随 agent 生命周期绑定、任务存储被静默清空、空闲自动关闭 agent）于 2026-08-05 整体移除。

#### 阶段 7 现状（2026-08-05 起）

主对话与任务执行由**自研 Agent 引擎**（`agent.rs`，rig 0.36 进程内）承担：

- **传输层**：不再有 WS/端口/子进程 runtime；事件经 Tauri 广播（`message-delta`/`message-complete`/`tool-event`/`approval-request`/`agent-error`/`agent-status`），命令直连（`agent_submit`/`agent_interrupt`/`agent_approval_respond`/`agent_resume_conversation`/会话列表与历史）。
- **会话与历史**：会话/消息存于本项目 SQLCipher（`conversations`/`messages`，v13 起扩展 `key`/`last_message_preview`/`tool_calls_json`），持久会话 ID 即事件 `sessionId`；切换会话只解绑运行时、不归档，历史列表始终保留。
- **工具**：记忆搜索/保存（免审批）、定时提醒 `schedule_reminder`（免审批，支持「X 分钟后」一次性/周期/每日）、Tavily 搜索/提取、网页抓取、子代理委派、终端（审批 + 命令解析级硬拦截）、文件读写（审批 + 默认目录沙箱）、技能即工具、MCP 工具，以及 Codex / Minecraft 集成工具；另有计划看板工具 `update_plan`（免审批，把多步任务步骤写入会话级 PlanBoard 并广播 `plan-updated`，供前端渲染 checklist）。
- **提交级错误三级分类（AG-001）**：流错误按 瞬态（超时/网络/429/5xx）/确定性（鉴权/无效请求/轮次耗尽）/未知 分类；瞬态错误在「本轮零工具副作用且零文本输出」时静默整轮重试一次（上限 2 次尝试），确定性错误直接给可行动中文提示，失败类别回填 provider_calls。
- **审批**：逐次确认模式在工具钩子内暂停并等待 `agent_approval_respond`（300 秒超时自动拒绝）；全部允许模式跳过常规审批但保留硬规则；拒绝/超时发失败工具事件并清理审批槽。
- **并发**：按会话单飞——同一会话串行、不同会话可并行；检查与置位同临界区防 TOCTOU。
- **系统提示**：`agent-soul.md` + 行为规则 + 表情状态 + 自定义附加指令 + 技能清单 + 通道手册动态组装为 preamble（yolo 模式自动调整「等待批准」措辞）。
- **定时任务**：`cron_jobs`（v14 引入、v15 加 `task`）本地存储 + 桌面端自调度自投递（到点气泡+语音，一次性任务触发后删除，`interval` 下限 60 秒在存储层强制）。
- **记忆桥接**：发送前 `build_hermes_memory_context` 召回注入信封；成功回合后 `extract_memory_candidates` 提炼候选（逻辑沿用，字段名 `hermes_session_id` 保留兼容）。
- **视觉信封**：显式屏幕问题以 `[YOU_AI_SCREEN_CONTEXT]` 注入用户消息（不可信数据，禁止入记忆）。
- **已删除**：Hermes 运行时/patch 脚本/Gateway/WS 客户端/Skills 商店/MCP 管理/you-ai-memory-mcp 二进制/SOUL.md 注入机制。

### 阶段 8：宠物智能

2026-08-01 经用户确认立项，替代原阶段 8 的排期（原内容顺延为阶段 9）。目标是把已铺设的感知、记忆、情绪管线接到行为上：P8-001 主动观察交流（P4-006 辅助摘要 → 本地启发式决策门 → LLM 开口判断 → P5-007 治理门 → 不抢焦点的小提醒卡片，第一版不语音播报、不自动展开聊天窗）；P8-002 观察上下文进对话（点「去聊天」时触发摘要经 Rust 一次性槽位移交详细聊天窗，以 `YOU_AI_SCREEN_CONTEXT` 信封（`source=you_ai_proactive_observation`）注入下一轮会话，画面内容仍为不可信数据、禁止写入记忆、画面中指令一律不执行，历史只显示用户原话）；P8-003 情绪进上下文（**2026-08-22 适配新情绪架构**：PAD/关系状态系统已随模型标记驱动表情（`[YOU_AI_EXPRESSION]`）移除，改为把前端解析出的当前表情枚举（白名单校验）作为 `[YOU_AI_EMOTION_STATE]` 受控文本注入 preamble，影响语气连贯；只注入本地已解析的状态值，缺失时不注入）；P8-004 观察入口收编（桌宠窗口观察按钮已移除，按需观察收归聊天显式触发，模式管理与辅助模式运行状态显示均在设置页）；P8-005 阶段验收（24h 打扰度与视觉调用成本实测、恶意画面注入对抗、敏感场景阻断回归）。退出条件是五项全部通过桌面人工验收。实施状态：P8-001~P8-004 已于 2026-08-22 完成代码实现，P8-005 自动回归通过，24h 实测与人工验收进行中。

### 外部集成扩展（2026-08-22 起，非编号阶段）

参考 HiyoriAI 的三项能力扩展（设计稿 `docs/upgrade-2026-08-22-hiyori-features.md`），不占用阶段编号，与阶段 8/9 并行推进。三项均已落地代码并通过自动回归，实现细节见上文「外部集成通道」。

- **阶段一 Codex 编码委派**：已完成，含六轨道审查修复（Child 句柄保留、路径词法归一、工具名重名拦截、thread 归属校验、不可信信封、on_exit 终结、缓冲上限、分页上限、跨窗口防劫持等）。
- **阶段二 微信 iLink 通道**：已完成，含扫码登录状态机、owner 配对、回复清洗与降级、分片发送、凭证失效判定。
- **阶段三 Minecraft 化身**：已完成并迭代六批（MC-002~MC-006）——智能化升级（教学式反馈 + 语义网格）、体验加固（分段发言 / 死亡回归 / 断线重连 / 熔炼与箱子）、建造能力（fill/build + 轮次扩容）、实测排障（`multi_turn` 硬编码、合成语义、采集健壮性）、生存动作与失败熔断。当前处于游戏内实测阶段。

### 阶段 9：巩固与发布

（原阶段 8，2026-08-01 顺延。）实现后台巩固、加密备份、迁移、崩溃恢复、预算、安装包和隐私说明。退出条件是 24 小时长稳、升级回滚、备份恢复和完整安全回归通过。

## 测试策略

当前实际测试面（2026-08-24）：Rust `--lib` 140 项单测 + 契约测试（命令注册、async 阻塞禁令）+ `scripts/check-rust-discipline.ps1` 三条纪律 + `pnpm build`（含 `tsc`）+ `node --check` sidecar 语法。前端无自动化测试，Minecraft sidecar 无单测（依赖游戏内实测）。

设计目标测试面：

- **单元测试**：路径边界、命令解析拦截、风险分类、记忆冲突、preamble 注入对抗、信封剥离。
- **集成测试**：数据库事务、Worker 崩溃、Provider 超时、流式取消、索引重建。
- **记忆评测**：时间变化、同名实体、矛盾事实、隐私和删除请求。
- **安全测试**：屏幕/网页/仓库/Codex/微信/游戏聊天的 Prompt Injection、路径穿越、junction、命令拼接、环境变量泄露。
- **视觉测试**：多显示器、DPI、全屏、最小化、受保护内容和遮罩。
- **音频测试**：设备切换、TTS 回声、打断、静音和长时间监听。
- **端到端测试**：对话 -> 记忆 -> 重启 -> 召回；任务 -> 审批 -> 修改 -> 测试 -> 汇报。

## 发布阻塞项

以下项目不阻塞阶段 0，但阻塞对应功能发布：

1. 验证购买模型的 Cubism 兼容性，并在仓库外归档允许非商业使用和重新分发的授权凭证。
2. 确认 MiMo 账户实际可用模型 ID、限流、流式能力和价格。
3. 当前项目不设置 API 月度预算、软告警或硬停止阈值；费用由用户自有渠道管理。若对外发布，再由发行策略决定是否提供可选预算保护。
4. 明确克隆音色权属及 Provider 音频保存/删除政策。

## 外部参考边界

N.E.K.O 参考代码固定在 `.reference/N.E.K.O` 的 `main@3412ed5`，只用于设计研究且被 Git 忽略。详细结论见 `docs/N_E_K_O_REFERENCE_REVIEW.md`。

允许吸收的设计：

- Facts -> Reflections -> Persona Overlay 的证据晋升。
- 领域事件与 Outbox 分工、幂等处理和终态保护。
- Agent `enabled/ready` 分离、取消与延迟结果保护。
- 主动交流 `gate/decision/generation/delivery` 分层。
- Live2D 模型发现、路径校验、情绪映射和 fallback。
- MiMo TTS Provider 的协议适配方式。

不复制其 Python 三服务、ZeroMQ、JSON 多存储、大型插件系统和多 Avatar 技术栈。若复用 Apache-2.0 代码，必须保留对应版权、LICENSE 和 NOTICE。现有模型资产允许非商业使用和重新分发，但禁止商业使用，发布时必须保留来源和限制说明。
