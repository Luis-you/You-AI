# You AI 技术方案

> 文档性质：稳定的产品与工程约束，不记录阶段性工作进度。  
> 当前状态：v1.3，阶段 0 PoC 进行中。
> 目标平台：Windows 优先。  
> 项目根目录：`F:\you_ai`。

## 文档职责

本文回答“要构建什么、采用什么架构、模块边界是什么、如何验收”。实际完成状态、下一任务和阻塞项以 [`PROJECT_PROGRESS.md`](PROJECT_PROGRESS.md) 为唯一事实源。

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
| LLM | MiMo 模型族优先 | 文本/代码首选 MiMo-V2-Flash，必须通过 Provider Adapter |
| 视觉 | MiMo 模型族优先 | 首选 MiMo-VL，实际 API 能力需在 PoC 验证 |
| TTS | MiMo 模型族优先 | 使用支持 TTS 的 MiMo Provider；模型 ID、流式能力和授权需验证 |
| 本地 STT | Whisper.cpp | PTT 起步，量化规格由目标机器基准决定 |
| 本地 Embedding | BGE-M3 INT8 ONNX | Worker 懒加载，默认 CPU 推理 |
| 屏幕感知 | 首次启动引导选择 | 未选择时保持关闭，推荐按需模式 |
| 音色克隆 | 首版关闭 | 权属和 Provider 保存/删除政策明确后再评估 |
| 代码代理 | 首发 L3 | 当前任务内可写；删除、安装、联网和 Git 写操作仍需确认 |
| Live2D | P0-003 首选 N.E.K.O `mao_pro`；MVP 默认待加载 PoC 后确认 | 三个模型允许非商业使用和重新分发；禁止商用；资产通过独立流程打包 |
| 目标机器 | Ryzen 7 H 260 / 32 GB / RTX 5060 Laptop 8 GB | 不允许多个大型本地模型同时常驻 |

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
| Storage | SQLCipher/SQLite、WAL、migrations | DB key 经 DPAPI 包装 |
| Search | FTS5、`sqlite-vec` | 向量是派生数据 |
| Embedding | BGE-M3 INT8、ONNX Runtime | 默认 CPU、按需加载 |
| STT | Whisper.cpp | 优先测试 `large-v3-turbo` Q5，保留 `medium` 降级 |
| Audio | WASAPI/CPAL、本地 VAD | 原始音频默认不落盘 |
| AI | Capability-based Provider Gateway | 领域层不引用厂商 SDK |

Provider Adapter 统一处理鉴权、能力声明、流式事件、取消、超时、重试、限流、费用和错误归一化。领域层按 `chat.stream`、`vision.analyze`、`tts.stream`、`structured_output` 等能力路由，不能根据模型名称写业务分支。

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

### 数据模型

- `events`：追加式事实事件和来源。
- `conversations`、`messages`：会话记录。
- `memory_items`：当前记忆内容、类型、置信度、重要度和敏感度。
- `memory_versions`：修订历史和证据。
- `memory_links`：人物、项目、承诺、因果等关系边。
- `memory_embeddings`：向量和模型版本。
- `emotion_snapshots`：低频情绪快照。
- `tasks`、`tool_runs`、`approvals`：任务与审计。
- `outbox`：可靠后台投递。

`memory_items` 至少包含 `id`、`type`、`content`、`subject`、`source_event_id`、`confidence`、`importance`、`sensitivity`、`valid_from`、`valid_to`、`supersedes_id`、`last_recalled_at`、`status`。

### 检索与冲突

1. 先按用户、项目、时间、敏感度和有效状态过滤。
2. 并行执行 FTS5 与向量召回。
3. 混合语义、关键词、时间、重要度、关系和重复惩罚排序。
4. 冲突时返回最新有效版本，并保留历史不确定性。
5. 生成带内部引用 ID 和 token 预算的 Context Pack。

初始权重由离线评测调整。没有评测证明前不增加 reranker 或图数据库。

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

### 已有模型资产

| 模型 | 本地路径 | 用途 | Git/发布策略 |
|---|---|---|---|
| N.E.K.O `mao_pro` | `assets/live2d/neko-mao-pro/` | P0-003 首选加载模型 | 允许非商用及重新分发；禁止商用；Git 忽略 |
| 玛丽偶像 4K | `assets/live2d/mari-idol-4k/玛丽偶像4K_vts/` | MVP 备选 | 允许非商用及重新分发；禁止商用；Git 忽略 |
| 玛丽偶像 8K | `assets/live2d/mari-idol-8k/玛丽偶像 _vts/` | 高清备选 | 允许非商用及重新分发；禁止商用；Git 忽略 |

玛丽模型为 Cubism `model3.json` Version 3，含 61 个参数和 42 个部件。4K/8K 包只有 `慌张`、`露齿笑` 两个表情，没有 `motion3.json`，且 EyeBlink/LipSync 分组为空。应用 Manifest 必须显式绑定：

- 眨眼：`ParamEyeLOpen`、`ParamEyeROpen`。
- 口型：`ParamMouthOpenY`、`ParamMouthForm`。
- 视线：`ParamEyeBallX`、`ParamEyeBallY`。
- 头部：`ParamAngleX`、`ParamAngleY`、`ParamAngleZ`。
- 身体：`ParamBodyAngleX`、`ParamBodyAngleY`、`ParamBodyAngleZ`。
- 呼吸：`ParamBreath`。

三个模型均可用于 You AI 的非商业开发、运行和重新分发，但不得用于商业用途。模型文件当前保持 Git 忽略，通过独立资产打包流程加入非商业安装包；发布包必须附带模型来源和非商业限制说明。不得修改购买模型原文件；表情注册和参数映射放在应用侧 Manifest。

### 音频链路

```text
麦克风 -> VAD / PTT -> Whisper.cpp -> Conversation Coordinator
回复文本 -> 流式 TTS -> 音频缓冲 -> viseme/RMS -> Live2D 口型
```

第一版先实现 PTT，再增加常驻唤醒。用户开始说话时立即停止播报。TTS 期间启用回声抑制或暂停唤醒判定。

MiMo TTS 接入前必须验证实际模型 ID、流式协议、预置音色授权、参考音频保留和删除方式。音色克隆保持关闭，不上传任何克隆参考音频。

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
| PTT 到 STT 首段 | < 1.5 s 目标 |
| 对话首个文本 token | 网络正常时 < 2.5 s 目标 |
| 原始截图持久化 | 默认 0 |
| Worker 故障 | 不退出主 UI，不损坏数据库 |
| 长稳测试 | 连续 24 小时无不可恢复错误 |

本地模型资源策略：

- Whisper 优先测试 `large-v3-turbo` Q5，保留 CPU 和 `medium` 降级路径。
- BGE-M3 使用 INT8 ONNX，默认 CPU 按需加载。
- 8 GB 显存优先用于渲染和低延迟 STT，不运行 MiMo-V2-Flash 本地版本。
- Whisper、BGE-M3、MiMo-VL、MiMo TTS 大模型不得同时常驻。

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

验证透明窗口、4K 模型、Cubism 兼容性、参数绑定、Windows Capture、Whisper、BGE-M3、`sqlite-vec` 和 MiMo Provider。退出条件是所有高风险依赖都有实测结论或已验证替代方案。

### 阶段 1：桌宠骨架

实现 Tauri Shell、Live2D、文本聊天、Provider 配置、密钥存储、基础数据库和流式回复。退出条件是设置可持久化、Provider 故障不崩溃、Live2D 连续运行 8 小时。

### 阶段 2：语音闭环

实现 PTT、Whisper、TTS、打断、口型和音频设备设置。退出条件是不会录入自身 TTS，静音立即生效，断网时本地 STT 可用。

### 阶段 3：记忆 v1

实现候选抽取、混合检索、冲突版本、敏感过滤、管理 UI、导出删除和索引重建。退出条件是跨重启召回、纠错、删除和重建测试通过。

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
3. 设定 API 月度预算、软告警和硬停止阈值。
4. 明确克隆音色权属及 Provider 音频保存/删除政策。
5. 基准测试后冻结 Whisper 和 BGE-M3 量化规格。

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
