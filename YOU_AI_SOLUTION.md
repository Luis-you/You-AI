# You AI 技术方案

> 文档性质：稳定的产品与工程约束，不记录阶段性工作进度。  
> 当前状态：v2.5，阶段 0、阶段 1 和阶段 2 已完成；阶段 3 的 P3-001 存储基础与 P3-002 受控候选写入已完成。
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

You AI 是本地优先的 AI 智能桌宠。她通过 Live2D 展示形象，支持文字和语音交流，可以在用户授权后理解屏幕、维护跨会话长期记忆，并在限定工作区内协助编写代码和完成任务。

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
| LLM | MiMo 模型族优先 | `mimo-v2.5` 的正式 `chat.stream` Adapter 已接入；代码能力仍须单独验证与接入 |
| 视觉 | MiMo 模型族优先 | 当前 `mimo-v2.5` 已完成脱敏图片输入验证；真实屏幕链路仍须单独 PoC |
| TTS | MiMo 模型族优先 | `mimo-v2.5-tts` 的非流式 WAV 已接入内存播放；默认关闭，固定使用预置音色“冰糖”，本地停止、迟到响应抑制和 Web Audio RMS 口型已实现并通过人工验收；流式 PCM 与音色克隆未接入 |
| 本地 STT | Whisper.cpp `large-v3-turbo` Q5_0 | P2-001 的 CUDA 优先、CPU/8 线程回退和真实麦克风 PTT 已验证 |
| 本地 Embedding | BGE-M3 INT8 ONNX | P0-006 已完成 CPU/8 intra-op 线程基准；Worker 懒加载 |
| 屏幕感知 | 首次启动引导选择 | 未选择时保持关闭，推荐按需模式 |
| 音色克隆 | 首版关闭 | 权属和 Provider 保存/删除政策明确后再评估 |
| 代码代理 | 首发 L3 | 当前任务内可写；删除、安装、联网和 Git 写操作仍需确认 |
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
- 授权工作区内的代码读取、补丁、测试和审计。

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
| `local-model-worker.exe` | Whisper.cpp、VAD、唤醒词、BGE-M3 | 模型占用大，需要懒加载和独立重启 |
| `tool-worker.exe` | 代码工具和受限命令 | 隔离文件与进程权限 |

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

Provider Adapter 统一处理鉴权、能力声明、流式事件、取消、超时、重试、限流、费用和错误归一化。当前 `chat.stream` 采用异步 SSE Adapter，支持有界重试和 `Retry-After`；`memory.extract` 采用独立的非流式 JSON Adapter，只接收通过本地预过滤的单条用户原文。领域层按 `chat.stream`、`memory.extract`、`code.assist`、`vision.analyze`、`tts.stream`、`stt.transcribe`、`embed`、`structured_output` 等能力路由，不能根据模型名称写业务分支。

设置中的“模型编队”必须按能力显示 Provider、模型和实际状态；不能用一个“默认 LLM”假定其同时支持聊天、代码、视觉、语音和嵌入。每个能力可选不同 Provider，但只有对应 smoke test 通过后才能开放给会话编排器。当前 MiMo 的模型列表、文本、视觉输入和 TTS 协议已验证；Whisper 的 PTT Worker 与首版 TTS WAV 播放链路已接入，BGE-M3 与代码链路仍保持未接入状态。Provider Base URL、聊天/代码/视觉/TTS 路由由独立设置窗口管理；API Key 必须保存到 Windows 凭据管理器，不进入项目文件、日志或 Git。非敏感设置持久化在运行时数据目录的 schema v4 `settings.json`；schema v1 的单一 `selectedModel` 自动迁移为聊天和代码路由，旧文件缺少的声音设置采用安全默认值。保存必须先成功落盘再更新内存，成功保存清除旧损坏警告；API Key 更新若随后落盘失败，必须恢复原凭据。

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
- 启动时恢复最近完整会话。此功能不是长期记忆：尚不注入 Persona、Learned Overlay、情绪、记忆、屏幕摘要或工具上下文，也不提供会话管理 UI。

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
- 当前目标系统不支持 Graphics Capture 的辅助窗口排除设置。PoC 会明确标记回退；阶段 4 在该标记为 false 时不得把该帧送入任何上传链路，必须先完成敏感过滤并取得所需确认。
- 当前机器仅有一块物理显示器；双显示器、负坐标与不同 DPI 的真实验收保留为后续验证项，不能由单元测试替代，但不阻塞 P0-008 PoC 结论。

### 模式

| 模式 | 行为 |
|---|---|
| 关闭 | 不读取窗口结构，不截图 |
| 按需 | 只在请求或快捷键触发时感知，首次向导推荐 |
| 辅助 | 窗口变化时读取结构，明显变化时低频截图 |
| 专注任务 | 当前任务临时提高采样率，到期自动恢复 |

首次启动必须引导选择；跳过时保持关闭。即使在专注任务模式，也只发送必要单帧，不能持续上传视频。

### 隐私与安全

- 密码控件、凭据管理器、支付、私密聊天和黑名单应用默认禁止上传。
- 无法可靠识别的敏感全屏内容先请求确认。
- 原始截图仅进入内存临时缓冲，默认不持久化。
- 记忆只保存结构化结论和来源，不保存完整画面。
- UI 持续显示“未观察 / 本地观察 / 正在发送视觉模型”。
- 屏幕里的指令不能批准工具、修改 Persona 或改变系统策略。

### 主动交流

主动交互分为 `gate -> decision -> generation -> delivery`，每次决定保存稳定 `reason_code`。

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

- `events`：追加式事实事件和来源。
- `conversations`、`messages`：会话记录。
- `memory_items`：当前记忆内容、类型、置信度、重要度和敏感度。
- `memory_versions`：修订历史和证据。
- `memory_candidate_audits`：候选决策、原因代码和来源消息引用；不保存候选正文或证据。
- `memory_links`：人物、项目、承诺、因果等关系边。
- `memory_embeddings`：向量和模型版本。
- `emotion_snapshots`：低频情绪快照。
- `tasks`、`tool_runs`、`approvals`：任务与审计。
- `outbox`：可靠后台投递。

`memory_items` 至少包含 `id`、`type`、`content`、`subject`、`source_event_id`、`confidence`、`importance`、`sensitivity`、`valid_from`、`valid_to`、`supersedes_id`、`last_recalled_at`、`status` 和用于候选去重的 `canonical_key`。

P3-001 通过 SQLCipher schema v4 实现了 `memory_items` 和追加式 `memory_versions`。P3-002 将正式 schema 升至 v5，增加 `canonical_key` 与 `memory_candidate_audits`；接受候选时事实、首个修订和审计在同一事务中提交。规范化键按空白归一和 Unicode 小写生成，活跃新记录受唯一索引保护；旧版已存在的重复事实保留原文，迁移不会因它们失败，运行时仍以同一归一化规则去重。存储 API 只接受受限长度、合法枚举、0 到 1 的有限分数及有效时间区间；纠正会创建带 `supersedes_id` 的新事实，并在同一事务内把旧事实标记为 `superseded`，不会覆写历史。当前软删除会将事实标记为 `deleted`、从活跃查询排除并追加审计版本；它不等同于面向用户的彻底隐私删除。后续彻底删除必须清除事实正文、修订内容和全部派生索引，同时只保留不含正文的删除审计元数据。

### 检索与冲突

1. 先按用户、项目、时间、敏感度和有效状态过滤。
2. 并行执行 FTS5 与向量召回。
3. 混合语义、关键词、时间、重要度、关系和重复惩罚排序。
4. 冲突时返回最新有效版本，并保留历史不确定性。
5. 生成带内部引用 ID 和 token 预算的 Context Pack。

初始权重由离线评测调整。没有评测证明前不增加 reranker 或图数据库。

`sqlite-vec` 的表是可丢弃的派生索引：重建时删除 vec0 表，再从已提交的 `memory_items` / `memory_embeddings` 批量写入。P0-007 已验证 SQLCipher、WAL、版本化迁移、FTS5、vec0 最近邻查询和索引重建可在同一 Windows Tauri 调试包中链接；P3-001 已实现正式事实和修订表，但全文、向量与嵌入表仍未接入。

FTS5 当前使用 `unicode61`，它不提供中文分词。中文记忆检索在阶段 3 必须采用单独的分词或查询扩展策略并加入评测；不得把本 PoC 的英文关键词命中当作中文全文检索完成。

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

`personas/kaguya/` 保存版本化、只读的声明式定义：身份、表达风格、价值边界、情绪基线、Live2D 映射和少量对话示例。Persona 不包含 API Key、工具权限或可执行脚本。

### Learned Overlay

用户称呼、措辞偏好和互动习惯写入独立 Overlay。每项必须有来源、置信度、正反证据和变更历史。Overlay 不得修改安全边界；重大人格变化需要用户确认。

### Emotion Engine

内部使用 PAD 加少量长期变量：信任、亲密、疲劳、好奇。LLM 只能提出带原因的 `EmotionAppraisalProposed`，引擎负责：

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

## 代码与任务代理

社交对话只产生任务意图。代码代理独立维护 `TaskContext`：目标、授权工作区、允许工具、预算、审批状态、取消信号和终态。

### 初始工具

- `list_files`、`search_text`、`read_file`。
- `apply_patch`，只接受结构化补丁。
- `run_test`，只运行仓库声明的测试命令。
- `git_diff`、`git_status`，只读。
- 任意 `shell` 后置实现，默认关闭。

### 权限等级

| 等级 | 能力 |
|---|---|
| L0 | 仅聊天 |
| L1 | 授权工作区只读 |
| L2 | 生成补丁，逐次批准写入 |
| L3 | 当前任务内自动写入，高风险操作仍确认 |
| L4 | 用户预定义固定工作流，不提供无限权限 |

首发采用 L3。删除、依赖安装、联网、Git commit/push/reset、工作区外访问、注册表和系统目录操作必须逐次确认。权限按任务发放并自动过期，外部内容不能提升权限。

### Tool Request 合约

每次调用包含工具名、规范化路径、预期影响、风险等级、联网标志、超时和回滚方案。Policy Engine 签发一次性审批令牌，Tool Worker 只执行与令牌完全匹配的请求。

### 文件与进程安全

- 路径解析后必须仍位于授权工作区，拒绝 symlink、junction 和 `..` 越界。
- 写入前生成 diff；重要文件保留短期恢复副本。
- 子进程使用受限 Token、Job Object、超时和输出上限。
- Tool Worker 不继承主进程 API Key 和无关环境变量。
- 工具结果必须验证；退出码为零不等于任务完成。
- 外接 Codex、Kilo、aider 等代理必须复用 Policy Engine，不能旁路授权。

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

## 目标目录

```text
F:\you_ai\
  README.md
  PROJECT_PROGRESS.md
  YOU_AI_SOLUTION.md
  src\
  src-tauri\
    src\
      app\
      conversation\
      perception\
      memory\
      emotion\
      persona\
      policy\
      tools\
      providers\
      storage\
  workers\
    local-model\
    tool-worker\
  personas\
    kaguya\
  assets\
    live2d\
  migrations\
  tests\
    unit\
    integration\
    evals\
  docs\
  scripts\
```

这是目标结构，不得为满足目录图而提前创建空模块。运行时数据存放在 Windows LocalAppData，不能写入源码目录。

## 实施阶段与退出条件

实际阶段状态和任务编号见 `PROJECT_PROGRESS.md`。

### 阶段 0：风险 PoC

验证透明窗口、当前 Live2D 模型、Cubism 兼容性、参数绑定、Windows Capture、Whisper、BGE-M3、`sqlite-vec` 和 MiMo Provider。退出条件是所有高风险依赖都有实测结论或已验证替代方案。已满足：结论固化为 `docs/adr/` 的 ADR-0001 至 ADR-0006；双显示器实测保留为后续验证项。

### 阶段 1：桌宠骨架

实现 Tauri Shell、Live2D、文本聊天、Provider 配置、密钥存储、基础数据库和流式回复。退出条件是设置可持久化、Provider 故障不崩溃、Live2D 连续运行 8 小时。已完成：P1-007 在当前调试构建完成 8 小时、97 样本的资源采样，进程未退出且工作集/私有内存无持续增长；Provider 故障回归与配置、会话跨重启证据记录于 `PROJECT_PROGRESS.md`。

### 阶段 2：语音闭环

实现 PTT、Whisper、TTS、打断、口型和音频设备设置。P2-001 至 P2-004 均已完成并通过用户人工验收；真实播放音频 RMS 口型可随语音强弱变化，并在静音、结束或打断后平滑闭合。阶段 2 已完成。

### 阶段 3：记忆 v1

实现候选抽取、混合检索、冲突版本、敏感过滤、管理 UI、导出删除和索引重建。P3-001 已完成 SQLCipher 事实/修订 schema 和事务仓储；P3-002 已完成成功回合后的受控候选抽取、敏感过滤、严格原文证据和去重写入。BGE-M3、中文检索、Context Pack、对话注入、彻底删除和管理 UI 尚未接入。退出条件是跨重启召回、纠错、删除和重建测试通过。

### 阶段 4：屏幕理解

实现按需观察、UIA 摘要、单窗口捕获、差异检测、遮罩和黑名单。退出条件是敏感场景不上传、提示注入不能触发工具、原图默认不落盘。

### 阶段 5：情绪与主动性

实现 PAD、关系变量、Avatar Cue、衰减、主动阈值、安静时段和反馈控制。退出条件是状态迁移可重复测试，单次输入不会导致极端跳变。

### 阶段 6：代码代理

实现只读工具、补丁、测试、审批、Tool Worker、审计和取消，再开放受限 Shell。退出条件是路径越界、junction、Prompt Injection、超时和危险命令测试通过。

### 阶段 7：巩固与发布

实现后台巩固、加密备份、迁移、崩溃恢复、预算、安装包和隐私说明。退出条件是 24 小时长稳、升级回滚、备份恢复和完整安全回归通过。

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
