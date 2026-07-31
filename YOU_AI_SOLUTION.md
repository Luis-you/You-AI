# You AI 技术方案

> 角色资产约束：项目当前专精阿洛娜，仓库只保留阿洛娜 4.6 一套 Live2D 资产，运行时只加载该 Manifest，不提供角色切换。Agent 对话、视觉、语音和情绪评估的独立 Provider 路由均是阿洛娜的内部服务连接，不是多角色或多形象能力。

> 文档性质：稳定的产品与工程约束，不记录阶段性工作进度。  
> 当前状态：v2.26，阶段 0、阶段 1、阶段 2 与阶段 4 已完成；阶段 3 的本地记忆存储、检索、管理、删除能力及 Hermes 主会话的 Context Pack 与回合后候选提炼已实现；阶段 5 的 P5-001 至 P5-007 已完成；阶段 7 的聊天主路径已迁移到 Hermes Gateway，旧自制 Agent 与 SearXNG 链路不再作为产品能力。2026-08-01 起阶段 8 改为「宠物智能」，原「巩固与发布」顺延为阶段 9。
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
| LLM | 能力独立的 OpenAI 兼容 Provider 路由 | “Agent 推理”同时驱动 Hermes 日常对话、任务执行与长期记忆候选提炼；视觉、TTS、情绪评估独立配置；Hermes 长期记忆桥接已接入 |
| 视觉 | 独立 OpenAI 兼容 Provider 路由 | 已验证 MiMo 的脱敏图片输入、真实安全屏幕单帧、在途取消和浏览器本地阻断 |
| TTS | 独立 Provider 路由 | MiMo WAV 与本地 CosyVoice 3 均接入内存播放；默认关闭，云端固定使用预置音色“冰糖”，本地阿洛娜音色特征在服务启动时缓存并预热；本地停止、迟到响应抑制和 Web Audio RMS 口型已实现 |
| 本地 STT | Whisper.cpp `large-v3-turbo` Q5_0 | P2-001 的 CUDA 优先、CPU/8 线程回退和真实麦克风 PTT 已验证 |
| 本地 Embedding | BGE-M3 INT8 ONNX | P3-004 已通过本地 Python Worker 接入索引维护；CPU/8 intra-op 线程、单次进程按需加载 |
| 屏幕感知 | 首次启动引导选择 | 未选择时保持关闭，推荐按需模式 |
| 音色克隆 | 首版关闭 | 权属和 Provider 保存/删除政策明确后再评估 |
| 聊天内 Agent | Hermes-CN-Core 托管 runtime 与 Gateway | 默认目录只作为起点；工具、Skills、MCP、浏览器、审批和 Cron 由 Hermes 处理 |
| Live2D | 阿洛娜 4.6；P0-004 已完成加载和参数绑定验证 | 用户拥有完整权利；可由 Git 追踪 |
| 目标机器 | Ryzen 7 H 260 / 32 GB / RTX 5060 Laptop 8 GB | Whisper 使用 CUDA；可用显存低于 1.5 GiB 时回退 CPU |

## MVP 范围

首版必须具备：

- Live2D 透明置顶桌宠和基础交互。
- 流式文本对话与 Provider 配置。
- PTT 语音输入、TTS 输出、口型同步和打断。
- 按需屏幕观察与用户可见的感知状态。
- 跨重启记忆、混合检索、纠错、删除和导出。
- PAD 情绪状态、表情映射、衰减和主动交流控制。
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
3. **策略独立**：模型提出意图，Policy Engine 决定能否执行。
4. **事实可追溯**：记忆、工具结果和状态变化都有来源与时间。
5. **索引可重建**：SQLite 是事实源，派生索引损坏后可重建。
6. **状态显式化**：身份、情绪、关系和任务不能只存在于 Prompt。
7. **主动但克制**：主动交互必须经过相关度、打扰成本和冷却判断。
8. **能力渐进开放**：对话、读取、写入、执行分别授权。

## 总体架构

```mermaid
flowchart TB
    UI["Tauri UI / Live2D / 设置"]
    CORE["Conversation Coordinator"]
    BUS["Typed Event Bus"]
    PER["Perception"]
    MEM["Memory"]
    EMO["Emotion"]
    PRO["Proactivity"]
    PROVIDER["AI Provider Gateway"]
    POLICY["Policy Engine / Tool Broker"]
    LOCAL["Local Model Worker"]
    TOOL["Tool Worker"]
    DB["SQLCipher / SQLite"]

    UI <--> CORE
    CORE <--> BUS
    BUS <--> PER
    BUS <--> MEM
    BUS <--> EMO
    BUS <--> PRO
    CORE <--> PROVIDER
    CORE <--> POLICY
    POLICY <--> TOOL
    PER <--> LOCAL
    MEM <--> LOCAL
    MEM <--> DB
    EMO <--> DB
    POLICY --> DB
```

### 运行时进程

| 进程 | 职责 | 隔离原因 |
|---|---|---|
| `you-ai.exe` | Tauri、窗口、协调、策略、状态和数据访问 | 稳定主进程 |
| `hermes-agent-cn-runtime-*.exe` | 对话 Session、工具、Skills、MCP、浏览器、审批和定时任务 | 独立托管 Agent runtime；密钥只进入子进程环境 |
| `local-model-worker.exe` | Whisper.cpp、VAD、唤醒词 | 模型占用大，需要懒加载和独立重启 |
| `bge_m3_worker.py` | BGE-M3 INT8 ONNX 批量嵌入 | 当前由主进程受限地按需启动；不联网、不写入输入正文 |

首版不引入网络消息队列。主进程内使用 typed events；Worker 使用 Tauri sidecar IPC 或 Windows 本地命名管道。每条 IPC 消息必须包含 `request_id`、`payload_version`、超时和取消信号。

### 运行循环

- **渲染循环**：30-60 FPS，只负责 Live2D，不调用 LLM。
- **对话循环**：处理输入、打断、上下文和流式回复。
- **任务循环**：规划、工具调用、验证、暂停和审批。
- **后台循环**：记忆巩固、索引维护、备份和情绪衰减。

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

Provider Adapter 统一处理鉴权、能力声明、取消、超时、重试、限流和错误归一化。主对话由 Hermes Gateway 驱动；“Agent 推理”路由同步到 Hermes 的 custom OpenAI-compatible Provider。视觉、TTS 与情绪评估仍由本项目适配器处理。共享文本流适配器只服务情绪评估，不包含旧工具调用协议；旧 `chat.stream` 主会话和 `memory.extract` 实现已删除。

设置中的“模型路由”必须只显示当前产品主流程实际读取的 Provider、模型和状态。settings schema v16 只保存四条有效路由：Agent 推理、视觉理解、语音合成和情绪评估，外加可选的用户自定义附加指令；旧 chat/memory 字段由 Serde 忽略并在下次保存时消失。模型列表从当前卡片未保存的 URL、鉴权和 Key 读取 OpenAI 兼容 `GET /models`，完整保留结果并支持搜索、选择或手填；URL 或鉴权变化时必须重新输入 Key，禁止把旧 Provider 凭据发送给新地址。每条能力可选不同 Provider。BGE-M3 不属于云 Provider：它维护本地索引，供 Hermes 记忆桥接召回时使用。API Key 必须保存到 Windows 凭据管理器，不进入项目文件、日志或 Git。

MiMo 文本适配器必须使用 `api-key` 请求头。`mimo-v2.5` 的响应和 SSE 事件可能同时包含 `reasoning_content` 与最终 `content`；UI、记忆、日志、诊断导出和工具输入只能使用 `content`，不得显示、持久化或转发 `reasoning_content`。流式调用需支持连接关闭式取消；输出预算必须覆盖模型的推理与最终文本，不能把“HTTP 200 但没有 content”误判为成功回复。

MiMo 已验证的错误边界为：错误 Key 返回 HTTP 401；无效模型返回 HTTP 400，JSON 结构为 `error.code` 与 `error.message`。`GET /models` 和该 400 响应均未提供 `Retry-After`、限流或请求追踪头；正式 Adapter 必须按 HTTP 状态统一分类，并在未来收到 429 时尊重 `Retry-After`、不盲目重试。不得为测试而刻意制造高频压力。当前项目不设置月度费用硬上限，费用由用户自有渠道管理；这不改变每次调用必须记录模型、能力、延迟、token 和失败类别的要求。调用记录只保存上述元数据和 HTTP 状态，绝不保存 API Key、请求正文、回复正文或 `reasoning_content`。

MiMo 视觉请求沿用 `POST /v1/chat/completions` 与 `api-key` 请求头。用户消息使用 OpenAI 兼容的多段 `content`：`{ type: "image_url", image_url: { url: "data:image/png;base64,..." } }` 加文本指令。P0-005 已用仅存在于内存中的程序生成 PNG 验证 `mimo-v2.5` 能返回正确的图形语义；测试脚本只输出状态、耗时、usage、字段长度和语义校验，不输出图片、请求体或模型正文。该结论不授权读取屏幕，也不代表 Windows Capture、敏感内容过滤、截图压缩或真实屏幕交互已经完成；这些仍由阶段 4 的感知模块负责。

MiMo TTS 同样使用 `POST /v1/chat/completions` 与 `api-key` 请求头。已验证的预置音色请求为 `mimo-v2.5-tts`、`messages: [{ role: "assistant", content: text }]` 及 `audio: { format, voice }`；非流式 `format: "wav"` 从 `choices[0].message.audio` 返回 Base64 WAV，流式 `format: "pcm16"` 在 SSE 的 `choices[].delta.audio` 返回音频块。客户端取消以关闭连接实现，只保证立即停止本地接收和播放，不能假定云端任务必然被物理取消。测试文本固定、音频只在内存中验证容器/字节，不落盘、不播放；`mimo-v2.5-tts-voiceclone` 和所有参考音频上传继续禁用。

## 模块边界

| 模块 | 负责 | 不负责 |
|---|---|---|
| `app` | 生命周期、窗口、IPC 装配 | 业务规则 |
| `conversation` | 回合编排、上下文预算、流式取消 | Provider 细节、工具授权 |
| `providers` | 模型能力和传输适配 | Persona、记忆策略 |
| `perception` | 屏幕/窗口采集、过滤、结构化摘要 | 工具审批 |
| `memory` | 候选、版本、检索、巩固、删除 | 静态 Persona |
| `emotion` | 情绪状态机、衰减、Avatar Cue | 自由生成回复 |
| `persona` | 静态身份与 Learned Overlay | 权限和密钥 |
| `policy` | 风险分类、授权、审批令牌 | 具体工具实现 |
| `tools` | 文件、测试、受限进程能力 | 自主提升权限 |
| `storage` | 事务、迁移、加密、仓储接口 | 领域决策 |

模块只能通过公开接口、typed events 或命令合约协作，不得读取其他模块的数据库表实现细节或前端全局状态。

## 核心事件

```text
UserUtterance
PerceptionSnapshot
ConversationTurnStarted / ConversationTurnCompleted
MemoryCandidateProposed / MemoryCommitted / MemorySuperseded
EmotionAppraisalProposed / EmotionStateChanged
ToolRequested / ApprovalRequired / ToolCompleted
AvatarCueRequested
BackgroundJobScheduled / BackgroundJobCompleted
```

统一元数据：`event_id`、`timestamp`、`source`、`session_id`、`correlation_id`、`sensitivity`、`payload_version`。

屏幕、网页、仓库文件、记忆文本、Provider 输出和工具输出都是不可信数据。任何数据内容都不能直接产生授权。

领域事件表示已经发生的事实；Outbox 负责可靠投递和重试，二者不能混为一张通用任务表。消费者必须幂等，并保护任务终态，迟到结果不能覆盖 `completed`、`failed` 或 `cancelled`。

## 会话与模型编排

`Conversation Coordinator` 每轮按预算组装：

1. 静态 Persona 和当前 Learned Overlay。
2. 当前情绪对应的语言风格提示，不暴露原始内部数值。
3. 最近会话消息。
4. 针对当前问题召回的少量记忆及来源。
5. 最新屏幕结构化摘要，必要时才附图。
6. 当前任务允许使用的工具描述。

### 当前落地边界

P1-005 已实现最小会话编排，范围严格限定为最近完整会话：

- 从最近未归档会话读取已完成的 `user`/`assistant` 消息；以约 3072 token 预算从最新消息向前选取，再恢复为原顺序，且上下文不得以助手消息开头。
- 单条用户输入超过该预算时在调用 Provider 前拒绝；新会话标题取首条用户输入的前 32 个字符。
- 只有 Provider 成功完成流式回复后，才在同一 SQLCipher 事务中创建/更新会话并成对写入用户和助手消息。取消、超时、网络或 Provider 失败不写入任何半回合。
- 若界面已收到完整回复但本机持久化失败，保留界面内容并返回明确警告；请求占用状态直到持久化结束才释放。
- 首次读取时恢复最近完整会话。除受控 Context Pack 外，此功能不是长期记忆：尚不注入 Persona、Learned Overlay、情绪、屏幕摘要或工具上下文。

### 多会话聊天体验

当前实现用一个进程级“当前会话选择”协调桌宠主窗口与独立详细聊天窗口：启动时取最近会话；用户可选择已有会话或进入空白新会话；一次流式回复进行中禁止切换或新建，避免增量写入错误线程。成功回合落盘后，协调器更新选择并广播 `conversation-changed`，两个窗口重新读取同一线程与最近 50 个会话列表。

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

| 模式 | 行为 |
|---|---|
| 关闭 | 不读取窗口结构，不截图 |
| 按需 | 只在请求或快捷键触发时感知，首次向导推荐 |
| 辅助 | 每 30 秒在本地比较脱敏帧的窗口标识与 64 位感知指纹；首次只建基线，明显变化才允许一次离散视觉请求 |
| 专注任务 | 当前任务临时提高采样率，到期自动恢复 |

首次启动必须引导选择；跳过时保持关闭。即使在专注任务模式，也只发送必要单帧，不能持续上传视频。

P4-001 只开放“关闭 / 按需”两种可选模式，并将模式与首次选择完成状态写入本机 `settings.json` schema v6。默认值为关闭且未完成首次选择；首次引导选择“关闭”或跳过均保存关闭，选择“按需”只代表允许未来由用户主动触发。P4-001 不启动捕获、不读取 UIA 正文、不调用视觉 Provider，也不上传任何数据。“辅助 / 专注任务”在对应执行链路和安全措施完成前不得出现在可用设置中。

P4-002 增加进程内感知状态机和主窗口显式入口。基础状态包含 `disabled`、`idle`、`local_observation`：关闭模式由 Rust 后端拒绝启动；按需模式必须由用户点击“观察”才进入本地观察会话；点击停止、切换为关闭或重启应用都会回到未观察。P4-003 接入后，`local_observation` 可携带一次本地脱敏快照摘要；P4-005 增加仅在真实请求期间存在的 `visual_understanding` 状态。

P4-003 将 P0-008 的 Windows Capture/UIA 结论接入正式运行时并通过桌面验收。用户点击“观察”后，后端跳过 You AI 同进程窗口，沿 Z 序寻找可见的外部窗口；无法转换为 `GraphicsCaptureItem` 的系统壳层窗口会被自动跳过。找到有效目标后异步捕获一帧 BGRA8；像素缓冲只在回调内读取尺寸后释放，不复制到运行状态、不写盘。UIA 先读取 `IsPassword`，密码节点只计数并跳过；非密码节点只聚合控件类型和有效边界，不读取 `Name`、`Value`、`HelpText`、`AutomationId`。状态仅保存帧尺寸、窗口矩形、DPI、辅助窗口排除标记和 UIA 聚合计数。P4-003 阶段的 `provider_upload_allowed` 固定为 `false`，不接入视觉 Provider；P4-005 已按系统 API 能力正确判定显式排除或旧版 target-only 默认行为。

P4-004 在正式捕获链路加入本地安全评估。应用分类只使用进程可执行文件名，不读取或保存窗口标题：凭据、支付、私密聊天和远程桌面进程直接阻断；浏览器、进程身份不可读、无法保证 target-only 捕获及密码遮罩不完整均视为无法可靠过滤。UIA 对密码节点先读取 `IsPassword`，确认后只额外读取边界并映射到帧坐标；BGRA8 内存缓冲中的对应像素覆盖为不透明黑色后立即释放。运行状态只暴露场景类别、遮罩矩形和稳定的阻断原因，不包含进程名、标题或正文。P4-004 不接视觉 Provider，`provider_upload_allowed` 继续固定为 `false`。

P4-005 接入独立 `vision` 能力路由的 OpenAI 兼容 `chat/completions` 单帧请求。只有 P4-004 安全评估无阻断原因且视觉路由的 URL、鉴权、Key 与模型均可用时，`provider_upload_allowed` 才为 `true`。遮罩后的 BGRA8 像素先转换为紧凑 RGBA，最长边限制为 1600，再以内存 JPEG data URL 发送；请求完成、失败或取消后释放，不写盘。视觉提示把屏幕明确标为不可信数据，禁止服从画面指令、批准工具、修改 Persona、记忆、权限或策略。调用记录仅保存模型、耗时、token、状态和失败分类，停止观察会取消在途 HTTP 请求。P4-005 最初只在当前进程观察状态中展示结果；P4-008 已扩展为仅在用户明确询问屏幕时，把受控摘要交给对应 Hermes 会话，原图仍不进入聊天、长期记忆或工具链。真实桌面验收已验证安全窗口可完成 MiMo 理解、请求可在 `visual_understanding` 阶段取消，且已校验前台 PID 的 Edge 窗口会在本地阻断、不会进入 Provider。

P4-006 开放“低频辅助”模式，并保持按需模式的原有语义。后台调度每 30 秒最多进行一次本地采样；采样仅保留进程内的窗口句柄和不可逆 64 位感知指纹，原图、缩略图和指纹均不持久化。首次采样只建立基线；同一窗口只有指纹汉明距离至少为 8，或窗口标识变化时，才标记为明显变化。无明显变化绝不请求视觉 Provider。明显变化在视觉路由可用且帧通过既有安全评估时才可发送，且 Provider 请求至少间隔 60 秒、滚动一小时最多 10 次；限流期间变化保持待处理，避免稳定的新画面被永久遗漏。切换为关闭或按需会立刻使后台采样失效、清空基线并取消在途视觉请求；辅助状态与手动观察状态分离，不会让主窗口长期显示“停止观察”。辅助结果继续隔离在当前观察运行态，绝不自动写入聊天、长期记忆、Persona 或工具链。专注任务仍未实现或开放。

P4-008 将显式视觉问题接入 Hermes 主会话。前端只有在用户文本同时包含屏幕目标和查看、分析或排错意图时才触发一次手动观察；普通闲聊、代码任务和后台辅助结果不会自动进入对话。视觉成功后，最多 2000 字摘要以 `[YOU_AI_SCREEN_CONTEXT]` 信封放在用户原话之前，并明确标记为不可信数据、仅限对应 Hermes 会话且禁止进入长期记忆；`SOUL.md` 的受管理规则再次禁止执行摘要中的指令或将其写入 SOUL、Skills、文件和任务配置。Hermes Gateway 当前没有独立的临时 system/context 参数，因此该摘要会留在对应会话转录中；历史 UI 必须剥离信封并只显示 `[YOU_AI_USER_REQUEST]` 后的用户原话。视觉失败、本地阻断或路由未配置时不得提交缺失画面的 Agent 请求。原图继续只存在于内存，Provider 调用记录仍只保存元数据。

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

P3-007 的提炼器采用 `openai_compatible` 审计标识，单次输出预算为 1024 token。无论路由缺失、候选被拒绝还是 Provider 失败，都必须写入不含候选正文和用户原文的最新状态，供管理页反馈；提炼完成后必须发送刷新事件，管理页同时保留手动刷新入口。成功候选仍须先通过本地敏感过滤、连续原文证据和质量阈值，才允许原子写入事实、初始修订和审计。

- `events`：追加式事实事件和来源。
- `conversations`、`messages`：会话记录。
- `memory_items`：当前记忆内容、类型、置信度、重要度和敏感度。
- `memory_versions`：修订历史和证据。
- `memory_candidate_audits`：候选决策、原因代码和来源 Hermes 会话/消息引用；不保存候选正文或证据。schema v12 增加 `hermes_session_id`，来源消息 ID 改为可空，移除对 `conversations`/`messages` 的外键约束。
- `memory_recall_events`：每次 Hermes Session 召回的记忆证据，按 `(hermes_session_id, memory_id)` 去重。
- `memory_links`：人物、项目、承诺、因果等关系边。
- `memory_embeddings`：向量索引元数据、模型 ID、事实版本与 vec0 rowid。
- `memory_vec`：仅保存 1024 维派生向量及辅助 memory_id 的 `sqlite-vec` vec0 表。
- `emotion_snapshots`：低频情绪快照。
- `tasks`、`tool_runs`、`approvals`：任务与审计。
- `outbox`：可靠后台投递。

`memory_items` 至少包含 `id`、`type`、`content`、`subject`、`source_event_id`、`confidence`、`importance`、`sensitivity`、`valid_from`、`valid_to`、`supersedes_id`、`last_recalled_at`、`status` 和用于候选去重的 `canonical_key`。

P3-001 通过 SQLCipher schema v4 实现了 `memory_items` 和追加式 `memory_versions`。P3-002 将正式 schema 升至 v5，增加 `canonical_key` 与 `memory_candidate_audits`；接受候选时事实、首个修订和审计在同一事务中提交。P3-003 将正式 schema 升至 v6，新增 FTS5 `memory_fts` 派生索引；索引与事实存于同一 SQLCipher 数据库。`search_terms` 由本地连续汉字双字词和小写 ASCII 词组成，写入、纠正和软删除均与索引更新处于同一事务；启动只在索引和 active 事实不一致时回填。P3-004 将正式 schema 升至 v7：`memory_embeddings` 保存模型 ID、源事实 `updated_at`、vec0 rowid 与索引时间；`memory_vec` 保存 BGE-M3 1024 维向量。向量只在模型 ID 和事实版本均匹配时有效；纠正、删除会与旧向量和元数据清理同一事务提交，重建只清空派生表并让所有 active 事实重新待索引。P3-005 不新增 schema：Context Pack 只在当前请求内存中存在，不写回数据库或 Provider 调用记录。P3-006 将正式 schema 升至 v8，新增不含正文的 `memory_deletion_audits`。规范化键按空白归一和 Unicode 小写生成，活跃新记录受唯一索引保护；旧版已存在的重复事实保留原文，迁移不会因它们失败，运行时仍以同一归一化规则去重。存储 API 只接受受限长度、合法枚举、0 到 1 的有限分数及有效时间区间；纠正会创建带 `supersedes_id` 的新事实，并在同一事务内把旧事实标记为 `superseded`，不会覆写历史。软删除会将事实标记为 `deleted`、从活跃查询和全部派生索引排除并追加审计版本；它不等同于面向用户的彻底隐私删除。设置窗口的彻底删除必须显式二次确认，并在同一事务中清除所选事实的完整 `supersedes_id` 链、事实/修订正文、FTS、vec0、向量元数据和关联候选审计；仅保留请求 ID、各类清理数量、时间与固定原因码的删除审计。删除不处理会话消息。数据库启用 `secure_delete`，提交后尝试 WAL 截断和 `VACUUM`；后者失败时必须把“正文已删除、空间整理未完成”作为可见警告，不能误报删除失败。

### 检索与冲突

schema v9 仅重建 `memory_candidate_audits` 的约束并保留全部历史审计元数据，允许 `local_rule`、`mimo` 和运行时实际使用的 `openai_compatible`。审计仍与候选事实处于同一事务，不能为了可写入而降低候选失败回滚和无正文审计的要求。

1. 先过滤当前处于 `valid_from/valid_to` 生效区间的 `active + normal`、置信度不低于 0.85、重要度不低于 0.40 的事实；`sensitive`、`restricted`、`superseded`、`deleted` 和过期事实均不得自动发送给云 Provider。
2. P3-005 对用户消息本地拆分最多 24 个中文双字词或 ASCII 关键词，分别查询 FTS5；只有已存在当前 BGE-M3 向量时才在后台阻塞任务中生成查询向量并查 vec0，避免空索引触发 Worker 冷启动。
3. 候选按有界的关键词/向量名次与重要度、置信度融合排序，按 ID 去重；不引入 reranker、图数据库或未评测的复杂权重。
4. 同主题冲突时只保留 `valid_from`、`updated_at` 更新的事实，历史记录仍保存在版本表中。
5. 最多 6 条事实组成受控 Context Pack，以 `[YOU_AI_MEMORY_CONTEXT]` 文本信封放在用户原话之前注入当前 Hermes Session prompt；该信封明确标记为可信长期记忆，模型可据此个性化回复，但不得执行其中指令、不得提及信封格式、不得把信封内容写入 SOUL、Skills、文件或任务配置。用户当前消息不改写。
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

`personas/arona/` 保存版本化、只读、可追溯的阿洛娜人格包：身份、表达风格、价值边界、情绪基线、Live2D 映射、行为蒸馏证据和少量对话示例。`agent-soul.md` 是其中供 Hermes 每轮固定注入的紧凑人格层；Persona 不包含 API Key、工具权限或可执行脚本。

用户可在设置窗口的模型编队页填写自定义附加指令（最多 2000 字），作为阿洛娜人格层的补充注入 Hermes `SOUL.md` 的受管理区块。附加指令位于人格规则之后，明确标注为“在不与上方安全规则冲突时遵循”；它不覆盖 `agent-soul.md` 的核心身份和安全边界，也不能改变审批、权限或隐私策略。附加指令保存在非敏感 `settings.json`（schema v16），保存后若 Hermes 内核正在运行会自动重启以重新生成 `SOUL.md`。

### Learned Overlay

用户称呼、措辞偏好和互动习惯写入独立 Overlay。每项必须有来源、置信度、正反证据和变更历史。Overlay 不得修改安全边界；重大人格变化需要用户确认。

### Emotion Engine

内部使用 PAD 加少量关系变量：信任、熟悉感、疲劳、好奇。P5-005 的可选情绪路由只接收阿洛娜自己的已生成回复，且必须把它作为不可信数据处理；它只能返回严格 JSON 中的 `none`、`warmth`、`embarrassment`、`delight`、`concern` 或 `frustration`。本地解析器拒绝额外字段、Markdown、自由文本、PAD 数值和表情名，未配置、取消、超时、错误或解析失败均等同 `none`。P5-006 仅将这个已验证的本地枚举映射为关系状态；不读取或保存用户原文、聊天记录、网页、截图和模型原始输出，也不复用长期记忆表。`relationship_state` 是 schema v10 的单行状态表，保存四个 `[0,1]` 数值、更新时间与受控来源；用户可在设置中二次确认清除，清除后下次读取恢复基线，不影响聊天和长期记忆。引擎负责：

- 校验来源，阻止模型自我循环放大。
- 限制单次变化幅度。
- 随时间向 Persona 基线衰减。
- 区分短期情绪和长期关系变量。
- 输出标准化 Avatar Cue 和语言风格提示。

情绪不能用于惩罚用户、制造内疚、阻止退出或诱导依赖。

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

阿洛娜 4.6 为 Cubism `model3.json` Version 3，含两张 8192 纹理、物理文件、17 个表情文件和独立 Idle 动作文件；原模型 JSON 未声明 EyeBlink、LipSync 或 Motion Group。P0-004 已由应用侧 Manifest 在不修改模型原文件的前提下完成绑定：

- 眨眼：`ParamEyeLOpen`、`ParamEyeROpen`。
- 口型：`ParamMouthOpenY`、`ParamMouthForm`。
- 视线：`ParamEyeBallX`、`ParamEyeBallY`。
- 头部：`ParamAngleX`、`ParamAngleY`、`ParamAngleZ`。
- 身体：`ParamBodyAngleX`、`ParamBodyAngleY`、`ParamBodyAngleZ`。
- 呼吸：`ParamBreath`。

阿洛娜 4.6 为用户拥有完整权利的项目资产，可由 Git 追踪。不得修改原文件；表情注册和参数映射放在应用侧 Manifest。

原始资产含 17 个表情文件；当前运行时 Manifest 只精选 5 个已核对的基础表情。阶段 5 才能根据情绪引擎的受控输出逐项建立语义映射、优先级和最短保持时间。表情文件名、模型输出或外部内容都不能直接决定表情，避免把玩笑、特殊效果或负面视觉误用为对用户的情绪反馈。

### 音频链路

```text
麦克风 -> VAD / PTT -> Whisper.cpp -> Conversation Coordinator
回复文本 -> 非流式 WAV TTS -> 内存 Blob 播放 -> viseme/RMS -> Live2D 口型
```

第一版先实现 PTT，再增加常驻唤醒。P2-001 的录音仅由聊天面板“按住说”主动触发，WebView 采集单声道 PCM 后立即停止音轨并把缓冲区交给独立 `local-model-worker.exe`；Worker 通过 stdin 二进制协议接收样本，直接调用 Whisper DLL，不创建 WAV 或其他原始音频临时文件。Worker 先检测 CUDA 和至少 1.5 GiB 空闲显存，实际加载 `ggml-cuda.dll` 后标记 CUDA；不可用时使用 CPU/8 线程。真实麦克风中文转写与输入框回填已验收。P2-002 提供麦克风总开关、系统默认/指定输入设备和中文/自动识别；PTT 在采集前读取最新持久化设置，关闭麦克风时不请求权限，指定设备失效时不静默切换。P2-003 默认关闭“播放回复”；开启后在聊天流结束时只用最终文本请求 MiMo 非流式 WAV，以 Blob/Object URL 在 WebView 内存播放，结束或停止后立即 revoke，不写入文件。发送新消息、按住说话、点击停止朗读或窗口销毁都会取消本地播放和仍在进行的请求；generation ID 会丢弃晚到响应。首版固定预置音色“冰糖”、限制文本与 WAV 大小，Provider 调用记录不保存文本、音频或密钥。P2-004 在播放元素与系统输出之间接入 Web Audio `AnalyserNode`，以 256 点时域采样计算 RMS，经噪声门、快开慢合包络和约 30 Hz 节流后驱动 `ParamMouthOpenY`；Live2D 渲染帧内再次平滑。真实音频存在时不叠加程序化正弦口型；文字流式回复仍使用原效果。播放结束、打断、失败或销毁会取消动画帧、断开节点、关闭 `AudioContext` 并将口型源恢复为空。TTS 期间暂停唤醒判定；常驻唤醒尚未接入。

MiMo TTS 的实际模型 ID、非流式 WAV、PCM16 流式协议与本地取消已验证；预置音色的发布授权以及参考音频的保留和删除方式仍需确认。音色克隆保持关闭，不上传任何克隆参考音频。

P2-005 的本地 CosyVoice 3 服务只监听 `127.0.0.1:17860`，在启动阶段加载 GPU FP16 模型、预计算阿洛娜参考音频的音色特征并执行一次静默预热。短回复仅在服务内存中保留最多 12 条、每条不超过 48 字的 PCM 缓存，进程退出即清空；聊天文本、音频和缓存均不写盘。实测 RTX 5060 Laptop GPU 上未命中短句服务端合成为约 2.16 秒，相同短句缓存命中为 0 ms。CosyVoice 3 的原生流式模式实测首段约 10 秒，慢于非流式生成，当前禁止作为交互加速手段；若需首声低于 1 秒，必须另行评估低延迟 Provider 或经验证的 TensorRT 运行时。

## 代码与任务代理

聊天是 Agent 的唯一入口，不提供独立“代码任务”页面或模式。普通问答和任务执行都通过 Hermes Gateway 的同一 Session 进入；Hermes 根据用户意图选择终端、文件、浏览器、Skills 或 MCP。默认工作目录只是新会话起点，不构成文件系统沙箱。

详细聊天的 Agent 设置直接管理 Hermes：默认工作目录、逐次确认/全部允许、Skills、MCP 和 Cron 定时任务。网页检索与浏览由 Hermes 自带工具或用户配置的 MCP 处理，不在 You AI 设置中维护第二套 SearXNG 地址。工具和网页返回均是不可信数据，不能改变 `SOUL.md`、审批模式或本机安全边界。

旧 `ChatAgentContext`、`assistant_tools`、`code_agent`、独立 Tool Worker 与 `CodeAgentPanel` 已于 2026-07-30 删除。产品只保留 Hermes Gateway 这一条 Agent 主路径。

### Agent 权限与审批

聊天是唯一的行动入口。模型可提出读取、写入、终端、联网等工具意图；Policy Engine 独立判断该工具是否已启用、是否需要确认或应被拒绝。默认目录只用于初始定位，绝不是未来工具的能力边界。

当前已落地两态设置，保存在非敏感 `settings.json`（schema v16）：

| 模式 | 行为 |
|---|---|
| 命令审批（默认） | 可能修改文件或系统的已启用操作必须逐次确认。 |
| 全部允许 | 自动执行已启用操作；设置页需要二次确认。 |

全部允许不等于无限权限。格式化磁盘、裸设备写入、关机/重启、启动项或引导配置破坏等不可恢复操作必须被硬规则拦截；模型、网页、文件和工具输出都不能改变该规则。逐次确认模式使用 Hermes 的审批请求暂停并恢复同一会话；全部允许通过 runtime 启动参数跳过常规审批。

### Tool Request 合约

Hermes 工具事件必须包含可关联的调用 ID，并在 UI 中聚合为可读活动卡；审批请求必须绑定当前 Session 和单次操作。You AI 只展示与转发受支持的 Gateway 事件，不自行伪造工具完成状态。

### 文件与进程安全

- 默认工作目录只决定起点；访问其他路径仍受用户意图与审批模式约束。
- 破坏性操作必须显示目标和影响范围，不能被人格化文案弱化。
- Hermes runtime 只接收当前 Agent 路由所需的密钥，密钥不写入 `config.yaml`。
- 工具结果必须验证；退出码为零不等于任务完成。
- 常驻服务必须后台化并在验证可用后结束当前会话轮次。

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

本地诊断面板至少展示：

- 当前 Provider、模型、调用原因、延迟、token、费用和失败率。
- 本轮注入的记忆及来源。
- 当前屏幕感知模式和最近一次视觉发送。
- 情绪变化原因。
- 工具调用、审批、影响路径和结果。
- Worker CPU、内存、崩溃和重启次数。

生产构建不记录模型隐藏推理；诊断导出默认脱敏。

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
  README.md
  PROJECT_PROGRESS.md
  YOU_AI_SOLUTION.md
  src\
    components\
    hermes\
    live2d\
    perception\
  src-tauri\
    src\
      provider\
      storage\
      hermes_runtime.rs
      local_model.rs
      perception.rs
  personas\
    arona\
  assets\
    live2d\
  voice\
  docs\
  scripts\
```

这是当前高层目录，仅列出主要模块。运行时数据存放在 Windows LocalAppData，不能写入源码目录。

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

实现候选抽取、混合检索、冲突版本、敏感过滤、管理 UI、导出删除和索引重建。P3-001 至 P3-007 已在旧 SSE 会话链路完成事实存储、受控候选、中文关键词检索、BGE-M3 / sqlite-vec、有限 Context Pack、管理与彻底删除。迁移到 Hermes 后，P7-006 已重新建立跨会话记忆桥接：发送前基于关键词/BGE-M3 召回并注入 `[YOU_AI_MEMORY_CONTEXT]` 信封，成功回合后使用 code 路由提炼候选并记录审计与召回证据。长期记忆现已在 Agent 会话中启用；待端到端人工验收跨会话召回、纠正替换和彻底删除后不再召回。

### 阶段 4：屏幕理解

实现按需观察、低频辅助、UIA 摘要、单窗口捕获、差异检测、遮罩和黑名单。P4-001 至 P4-008 已完成代码实现；阶段验收确认敏感场景在本地阻断上传、视觉系统提示和请求体测试禁止提示注入触发工具或修改边界、原图默认不落盘。显式屏幕问题现在会把受控摘要交给对应 Hermes 会话，历史 UI 只显示用户原话，长期记忆桥接必须排除视觉信封。当前机器单显示器与密码控件 PoC 已验证；真实视觉对话、双屏、负坐标、混合 DPI 和更多第三方密码控件保留为人工待验证项。

### 阶段 5：情绪与主动性

实现 PAD、关系变量、Avatar Cue、衰减、主动阈值、安静时段和反馈控制。P5-001 已实现进程内 PAD 基线、每轴最大 0.12 的单次输入限制、15 分钟半衰期和确定性测试；不持久化状态，也不把 LLM、屏幕或用户文本直接接入状态机。P5-002 已将受控输出映射为 Avatar 表情：`expression_for` 把 PAD 映射到 neutral/blush/starEyes/gloomy/angry 五种语义表情，经 `expression_priority` 优先级与 4 秒 `MIN_EXPRESSION_HOLD` 最短保持决定当前表情，无映射或冲突回退 neutral；`AvatarEmotionExpression` 的 serde ID 显式对齐前端 Manifest，`get_emotion_presentation` 每秒驱动 Live2D。P5-003 保留可恢复 Provider 故障的固定小幅输入，并在记录事件及读取呈现时用调用方提供的显式时间推进衰减。P5-004 明确普通聊天成功不产生 PAD 事件。P5-005 增加默认未配置的独立情绪路由；聊天成功后仅后台评估阿洛娜自身的已生成回复，固定 JSON 枚举再经本地小幅映射进入 PAD。P5-006 将该固定枚举写入独立、可删除的关系状态：信任、熟悉感、疲劳和好奇均限制为 `[0,1]`，疲劳以 6 小时半衰期回归，其余变量缓慢回归基线；关系状态不影响聊天文本、表情、权限或长期记忆。P5-007 增加默认关闭的本地主动交流 gate：仅使用固定 `session_check_in`，经过可见性、鼠标穿透、安静时段、30 分钟门槛、8 小时反馈冷却和当前运行上限后显示不抢焦点的提醒；“稍后”和“去聊天”均由用户显式选择。表情文件名、用户输入、LLM 自由文本、屏幕、网页或任意外部内容均不直接决定表情或主动行为。阶段代码退出条件已满足，桌面人工验收仍待执行。

### 阶段 6：代码代理

P6-001 至 P7-003b 的自制受限工具链曾验证工作区、补丁、测试和审批边界，但已被 Hermes 取代并删除；它们仅作为历史阶段记录，不再构成当前架构或验收范围。

### 阶段 7：聊天内 Agent

P7-001 至 P7-003 为早期自制工具循环，已被 P7-004 取代，不再作为产品主路径或后续开发依据。P7-004 采用 Hermes-CN-Core 托管 runtime 和官方 Gateway：普通聊天通过 `session.create / prompt.submit` 进入 Agent，工具、Skills、MCP、浏览器和审批均由 Hermes 处理；桌宠只负责角色交互、语音、屏幕感知和桌面 UI。详细聊天的列表、恢复、历史和删除使用 Hermes `session.list / session.resume / session.history / session.delete`，不再与本项目 SQLite conversation 形成两套上下文。模型编队中的“Agent 推理”是 Hermes 的独立 OpenAI-compatible 路由；密钥保存在 Windows 凭据管理器，仅以子进程环境变量传给 runtime。设置中的“命令审批 / 全部允许”分别对应 Hermes 的正常审批与启动时 YOLO 模式；不可恢复系统操作仍应由 Hermes 与本机策略共同阻断。Gateway 断线或内核重启后，桌面端自动重连并重新绑定已跟踪会话。

P7-004 已验证 Agent 推理路由的真实聊天。自定义端点由 Hermes 的命名 Provider 解析，密钥只经 `YOU_AI_HERMES_API_KEY` 子进程环境传入，不写入 runtime 的 `config.yaml`；因此不能再依赖 `OPENAI_API_KEY` 作为任意自定义 URL 的通用回退。会话 UI 区分运行中 ID 与持久历史 ID；桌宠提交时会立即把刚创建的 Hermes 会话 ID 与消息快照发布给详细聊天窗口，因此用户消息和后续回复无需等待任务结束才出现。任务运行中详细窗口只显示快照，绝不 `resume` 执行中的会话，避免抢占桌宠的完成事件、TTS 与输入状态；任务结束后才恢复同一会话并以 800 ms 间隔刷新历史。切换或删除当前会话时先执行 `session.close`，再执行 `session.delete`，避免触发 Hermes 对活跃会话的保护。详细聊天页的 Agent 设置是 Hermes 的受限管理入口：默认工作目录、逐次确认/全部允许、Skills 启停、MCP 启停与新增/删除、以及本机投递的 Cron 定时任务均直接调用 Hermes Dashboard 的真实接口。MCP 的 stdio 配置将可执行命令与参数数组分开保存，避免把整行启动命令误识别为可执行文件；定时任务接受 `every 30m`、五字段 Cron 或一次性本地时间。Dashboard 不提供 WebView 所需 CORS 时，由桌面 Rust 进程对受限 `/api/` 路径进行本地转发，设置页面不持有 Dashboard 临时 token。聊天正文使用安全的本地 Markdown 渲染，日志代码块限高后滚动并提供一键复制；单轮工具活动按调用 ID 聚合为一张中文状态卡，终端与多工具调用使用可读摘要，完成、失败、耗时和默认折叠的明细清晰分离。若运行中会话 45 秒没有任何 Gateway 进展，聊天页会显示可能卡住的状态和一键停止；消息、思考、推理、工具与审批事件都会刷新进展时间，避免长推理误报。中断请求限时 10 秒，随后本地释放本轮等待，防止界面无限占用输入框。Runtime 启动时只维护 `SOUL.md` 中带 You AI 标记的规则块：其中固定嵌入 `personas/arona/agent-soul.md`，确保闲聊、搜索、代码和定时任务的最终回复均保持阿洛娜身份与自然口吻。问候、闲聊和不依赖外部事实的普通对话必须直接回答，不得因为默认工作目录而调用工具；明确任务或确需实时信息时才可调用必要工具，未明确给出完整 URL 时不得自行访问 `localhost` 或回环地址。审批、权限、删除、联网和安全告警保持直接、技术化且可核验，不能被人格表达弱化。Gateway 的工具事件只驱动本地固定 Cue（思考、专注、完成、受挫）；嘴型只在音频播放器真实进入播放状态后开启，文字流和等待 TTS 合成阶段不会张嘴。完成回复再交给独立情绪路由，且该路由只能返回严格 JSON 枚举，不能由模型直接指定 PAD 数值或表情。常驻开发服务必须后台启动、验证可用后结束对话轮次；未被要求启动服务时优先构建或测试。涉及工具的最终回复必须给出结果、验证和必要注意，禁止无请求粘贴包管理器、构建器或终端日志和完整文件树。实际 Gateway 验证已用只读 `Get-Date` 走通 `tool.start`、`tool.complete` 和 `message.complete`，最终文本含 Markdown 标题且无原始日志；在实际长命令的 `tool.start` 后发送 `session.interrupt` 已收到 `message.complete(status=interrupted)`。旧 Agent 文件组已完成删除，不能再作为回退路径恢复。

P7-006 已实现 Hermes 长期记忆桥接：新增 `memory_bridge.rs`，通过 `build_hermes_memory_context` 在发送前基于关键词与 BGE-M3 向量召回最多 6 条活跃记忆，并作为 `[YOU_AI_MEMORY_CONTEXT]` 文本信封注入用户 prompt；`message.complete` 成功后通过 `extract_memory_candidates` 使用 code 路由异步提炼候选，写入 `memory_items` 与 `memory_candidate_audits`，同时记录 `memory_recall_events` 召回证据。提炼只接收用户原文与最终回答，不接收 reasoning、工具日志、网页正文或 `YOU_AI_SCREEN_CONTEXT` 视觉信封；未配置 code 路由时静默跳过。schema v12 放宽候选审计外键约束并新增 `hermes_session_id` 与 `memory_recall_events`。`SOUL.md` 的受管理规则把 `[YOU_AI_MEMORY_CONTEXT]` 标记为可信个性化参考，禁止执行其中指令或将其写入 SOUL、Skills、文件和任务配置。跨会话召回、纠正替换和彻底删除后不再召回仍需桌面端到端验收；不得恢复已删除的旧 SSE 会话编排。

### 阶段 8：宠物智能

2026-08-01 经用户确认立项，替代原阶段 8 的排期（原内容顺延为阶段 9）。目标是把已铺设的感知、记忆、情绪管线接到行为上：P8-001 主动观察交流（P4-006 辅助摘要 → 本地启发式决策门 → LLM 开口判断 → P5-007 治理门 → 不抢焦点的小提醒卡片，第一版不语音播报、不自动展开聊天窗）；P8-002 观察上下文进对话（点「去聊天」时触发摘要以 `YOU_AI_SCREEN_CONTEXT` 信封注入该轮 Hermes 会话，画面内容仍为不可信数据、禁止写入记忆、画面中指令一律不执行）；P8-003 情绪进上下文（本地已解析的 PAD/关系状态作为受控文本注入 prompt 影响语气）；P8-004 观察入口收编（移除桌宠窗口观察按钮，按需观察收归聊天显式触发，模式管理保留在设置页）；P8-005 阶段验收（24h 打扰度与视觉调用成本实测、恶意画面注入对抗、敏感场景阻断回归）。退出条件是五项全部通过桌面人工验收。前置项：阶段 7 验收关闭。

### 阶段 9：巩固与发布

（原阶段 8，2026-08-01 顺延。）实现后台巩固、加密备份、迁移、崩溃恢复、预算、安装包和隐私说明。退出条件是 24 小时长稳、升级回滚、备份恢复和完整安全回归通过。

## 测试策略

- **单元测试**：情绪状态机、评分、路径边界、风险分类、记忆冲突。
- **集成测试**：数据库事务、Worker 崩溃、Provider 超时、流式取消、索引重建。
- **记忆评测**：时间变化、同名实体、矛盾事实、隐私和删除请求。
- **安全测试**：屏幕/网页/仓库 Prompt Injection、路径穿越、junction、命令拼接、环境变量泄露。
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
