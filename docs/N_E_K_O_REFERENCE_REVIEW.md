# N.E.K.O 参考项目评审

> 上游项目：<https://github.com/Project-N-E-K-O/N.E.K.O>  
> 审阅基线：`main@3412ed5`  
> 许可证：Apache-2.0，根目录包含 `LICENSE` 与 `NOTICE`  
> 用途：为 You AI 提供架构参考，不作为运行时依赖。

## 1. 总体判断

N.E.K.O 已经覆盖实时语音、屏幕理解、长期记忆、主动搭话、多形态 Avatar、Agent 和插件等完整场景，领域经验很有价值。但它当前是 Python 3.11 + FastAPI + 多本地服务 + Web 前端的成熟大型项目，依赖面和历史兼容层都很重。

You AI 应吸收它的领域契约、故障恢复和安全边界，不应直接复制其三服务部署、JSON 多存储或大规模 Provider/插件实现。继续采用 Tauri 2 + Rust 模块化单体 + 隔离 Worker + SQLite 单一事实源。

## 2. 应直接吸收的设计

### 2.1 记忆不是一个向量库

N.E.K.O 将记忆划分为：

- 有界 Recent Context。
- 原始时间序列事件。
- 原子 Facts。
- 从多条事实归纳出的 Reflections。
- 稳定 Persona 知识。

这与 You AI 的方向一致，应进一步吸收以下机制：

1. 事实先去重，再进入反思合成。
2. Reflection ID 由来源 Fact IDs 派生，使重试保持幂等。
3. 反思先处于 tentative/pending，不能直接污染稳定 Persona。
4. 用户确认、否定和忽略形成独立证据。
5. 正负证据使用不同衰减时钟，不能互相刷新。
6. Promotion 写入前重新检查状态，避免迟到的 LLM 结果覆盖新事实。
7. Persona 与 Reflection 分别设置 Prompt Token Budget。

You AI 不照搬其 JSON 文件布局，以上状态统一进入 SQLite 事务和版本表。

### 2.2 事件日志与 Outbox 解决不同问题

N.E.K.O 区分：

- Event Journal：记录状态变化，支持崩溃后的幂等重放。
- Outbox：保证昂贵的后台提取、总结或跨模块操作最终被处理。

You AI 应在 SQLite 中实现同一语义：

- `domain_events` 保存已提交领域事件。
- `outbox_jobs` 保存待执行后台任务、重试次数、下一次运行时间和 dead-letter 原因。
- 业务状态、领域事件和 outbox 记录在同一事务提交。
- Worker 通过 lease 领取任务，完成后幂等确认。

不要把所有数据都改造成 Event Sourcing；只为需要恢复和审计的关键状态记录事件。

### 2.3 Agent 的启用状态与可执行状态分离

N.E.K.O 的 Agent 使用任务注册表、能力探测、去重、取消、终态保护和结果回传。值得吸收：

- `enabled` 只表示用户允许，`ready` 才表示依赖和 Provider 可用。
- 同类桌面控制任务串行执行。
- 任务有 `queued/running/completed/failed/cancelled` 明确终态。
- 取消先更新本地终态，再异步停止 Provider。
- 迟到结果不得覆盖 cancelled/failed/completed。
- 回调结果不能再次触发同一个任务分析循环。
- Deferred 任务必须有硬超时，不能永久停留在 running。

You AI 的 L3 代码代理应采用同样的终态规则，并继续由 Policy Engine 管理文件和进程权限。

### 2.4 主动交互采用领域流水线

N.E.K.O 将主动搭话拆分为：

```text
entry gate
activity/focus gate
source collection
decision
generation
dedup/output guard
delivery commit
history/metrics
lifecycle finalize
```

You AI 应保持这条清晰流水线，并额外增加隐私状态和用户打断成本。Router/IPC 只做协议适配；决策、状态、内容生成和投递分别拥有唯一负责人。

所有拒绝原因使用稳定 `reason_code`，便于 UI 解释、测试和调参。用户在生成期间开始输入时，应在发送前再次执行抢占检查。

### 2.5 Live2D 采用模型目录与逻辑情绪映射

N.E.K.O 的模型系统有三个值得复用的约束：

- 从 `.model3.json` 发现模型，并保持资源相对目录结构。
- 情绪映射是逻辑层：`happy -> motions[] + expressions[]`。
- 模型缺少动作或表情时允许单边 fallback。

You AI 应建立自己的 `asset.manifest.json`，记录：

- 入口 `model3.json`。
- 显式口型、眼睛、视线和身体参数。
- 逻辑情绪到 expression/motion/parameter preset 的映射。
- 资产来源、许可证类别、是否允许打包分发。
- 文件哈希与导入时间。

所有资源路径必须规范化后仍位于模型根目录，禁止 `..`、绝对路径、URL 和符号链接越界。

### 2.6 MiMo TTS 已有可参考实现

N.E.K.O 当前适配的是：

- `mimo-v2.5-tts`：预置音色。
- `mimo-v2.5-tts-voiceclone`：声音克隆。
- `mimo-v2.5-tts-voicedesign`：声音设计。
- API Base URL：`https://api.xiaomimimo.com/v1`。
- 协议：OpenAI-compatible `chat/completions`，声音通过 `audio.voice` 指定。

最重要的隐私事实：MiMo Voice Clone 不创建远端 `voice_id`，而是把参考音频编码成 `data:audio/...;base64,...`，在每次合成请求中内联上传。

因此 You AI 的决策保持不变：

- 首版使用 MiMo 预置授权音色。
- 音色克隆默认关闭。
- 开启克隆前必须确认素材权属、本人同意、每次上传行为和 Provider 日志/保留政策。
- 参考音频不得混入普通记忆、日志或云同步。

## 3. 不应照搬的部分

| N.E.K.O 现状 | You AI 处理 |
|---|---|
| Main/Memory/Agent 三个本地服务 + ZeroMQ + HTTP | MVP 使用 Tauri 主进程和两个隔离 Worker；Typed IPC 足够 |
| Recent/Facts/Reflection/Persona 多个 JSON 与 SQLite 并存 | SQLite/SQLCipher 为唯一事实源，索引可重建 |
| Python 依赖面大，包含大量 Provider、平台和插件 | 首版只实现 MiMo、Live2D、记忆、屏幕和 L3 代码代理 |
| Steam Workshop、VRM、MMD、PNGTuber 同时支持 | 首版只支持 Live2D，模型接口保留但不实现其他渲染器 |
| 多种桌面/浏览器/远程 Agent channel | 首版只实现工作区代码工具；其他 channel 后置 |
| 大量历史兼容 facade 和全局状态 | 新项目从 typed contracts 与单一状态所有者起步 |

## 4. N.E.K.O 模型资产判断

仓库实际包含：

- 一个 Live2D 模型：`static/mao_pro`。
- 两个 VRM 模型。
- 一个 MMD/PMX 模型。

`mao_pro` 约包含一张 4096 纹理、8 个表情、7 个动作、物理和 Pose，功能比当前购买的玛丽模型完整，适合作为动作/情绪映射测试样本。

但是仓库没有发现 `static/mao_pro` 的资产专用许可证或作者声明。根目录 Apache-2.0 和 NOTICE 覆盖项目整体，但 Live2D 源画、建模权以及 Cubism Runtime 再分发仍可能存在额外条件。

当前处理：

- 已复制到 `assets/live2d/neko-mao-pro/`，仅供本机开发和动作/情绪映射测试。
- 该目录已加入 `.gitignore`，不进入 You AI 远程仓库或发布包。
- 若要随 You AI 发布，先向上游确认资产再分发权，并保留 Apache LICENSE/NOTICE 与模型来源记录。
- VRM/MMD 同样逐资产核对，不因根仓库开源就自动视为可商用素材。

## 5. 参考代码位置

本地参考工作区：

```text
F:\you_ai\.reference\N.E.K.O
```

重点文件：

```text
docs/architecture/memory-system.md
docs/design/memory-evidence-rfc.md
docs/design/memory-event-log-rfc.md
docs/architecture/agent-system.md
docs/design/proactive-chat-domain-refactor-design.md
docs/frontend/live2d.md
app/memory_server/
app/agent_server/
memory/
main_logic/proactive_chat/
static/live2d/
utils/tts/providers/mimo.py
```

该目录被 You AI 根 `.gitignore` 排除，不作为依赖、子模块或待提交代码。需要复用 Apache-2.0 源码时，应逐文件迁移、保留版权头和 NOTICE，并按 You AI 的 Rust/TypeScript 边界重新实现，而不是整目录复制。

## 6. 对最终方案的影响

最终架构不改变技术栈，但增加以下工程要求：

1. Memory Service 增加 evidence lifecycle、outbox 和迟到结果保护。
2. Agent Task 增加 `enabled/ready` 分离、终态保护和 deferred timeout。
3. Proactivity Engine 使用稳定 reason codes 和发送前抢占检查。
4. Avatar Manifest 支持动作缺失 fallback 与显式参数绑定。
5. MiMo TTS 首版只开放预置音色，克隆作为高隐私功能单独验收。
