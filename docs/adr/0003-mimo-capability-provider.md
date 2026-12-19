# ADR-0003：AI Provider 采用能力路由的 MiMo Adapter

- 状态：已接受
- 日期：2026-07-26
- 来源任务：P0-005

## 背景

项目需要云端聊天/代码、视觉、TTS 能力，首选 MiMo 模型族（Base URL `https://api.xiaomimimo.com/v1`）。不能假定单一"默认大模型"同时具备所有能力，也不能把厂商 SDK 写死进领域层。API Key 等敏感配置必须安全存储。

## 决策

- 领域层按能力路由（`chat.stream`、`code.assist`、`vision.analyze`、`tts.stream`、`stt.transcribe`、`embed` 等），Provider Adapter 统一处理鉴权、流式、取消、超时、重试和错误归一化；不得按模型名称写业务分支。
- 每个能力必须分别声明 Provider、模型和验证状态；只有对应 smoke test 通过后才开放给会话编排器。设置窗口以"模型编队"呈现真实状态，未验证能力不提供无效开关。
- MiMo 鉴权使用 `api-key` 请求头。`mimo-v2.5` 响应中的 `reasoning_content` 绝不进入 UI、记忆、日志、诊断导出或工具输入，只有最终 `content` 可用；输出预算必须覆盖推理与最终文本，"HTTP 200 但没有 content"不得判为成功。
- 流式取消以客户端关闭连接实现，只保证本地停止接收，不假定云端物理取消。
- 错误按 HTTP 状态统一分类（401 鉴权失败、400 请求错误，JSON 结构 `error.code`/`error.message`）；未来收到 429 时尊重 `Retry-After`，不盲目重试，不为测试人为施压触发 429。
- API Key 只经 `keyring`（显式启用 `windows-native`）写入 Windows 凭据管理器，保存后立即回读校验；环境变量 Key 仅作临时调试回退并在 UI 中明确标识。不设置项目月度费用硬上限，但每次调用必须记录模型、能力、延迟、token 和失败类别。
- 音色克隆（`mimo-v2.5-tts-voiceclone`）和参考音频上传保持禁用。

## 实测证据

- `GET /v1/models` 返回 `mimo-v2.5`、`mimo-v2.5-asr`、`mimo-v2.5-pro`、`mimo-v2.5-tts`、`mimo-v2.5-tts-voiceclone`、`mimo-v2.5-tts-voicedesign`。
- 文本（`scripts/mimo-text-smoke.ps1`）：普通请求 HTTP 200、完成延迟约 3.6–4.8 s；SSE 首段生成内容约 0.8–2.9 s、以 `[DONE]` 结束；首段后关闭连接可取消；假 Key 返回 401。
- 视觉（`scripts/mimo-vision-smoke.ps1`）：内存生成 PNG 以 `image_url` 数据 URI 输入，HTTP 200、完成延迟 8.09 s、usage 346/430/776，6/6 图形语义校验通过。
- TTS（`scripts/mimo-tts-smoke.ps1`）：非流式 `wav` 返回 Base64 WAV（一次样本 1.70 s、176,684 字节、usage 137/25/162）；流式 `pcm16` SSE 首音频约 0.70 s、正常完成 14 个音频事件；首块后关闭连接本地立即停止接收。音频未播放、未落盘。
- 边界（`scripts/mimo-provider-boundary-smoke.ps1`）：错误 Key 401、无效模型 400；正常与 400 响应均无 `Retry-After`、限流或追踪头。

## 被拒替代方案

- **领域层直接引用厂商 SDK / 单一默认 LLM**：能力不可假定（列表可见 ≠ 能力可用），且更换 Provider 需要重写业务层。
- **API Key 存配置文件或环境变量持久化**：明文落盘风险；Windows 凭据管理器是平台标准做法。
- **`keyring` 默认 feature**：Windows 上会退回进程内 mock 存储导致假保存，必须显式 `windows-native`（P0-005 修复实测）。

## 后果与剩余风险

- MiMo 未公开限流、价格或请求追踪头（B-001），可观测性受限；正式 Adapter 必须通用处理未来 429。
- 预置音色发布授权与音色克隆数据政策未知（B-002），阻塞语音发布，不阻塞开发。
- 协议验证 ≠ 功能接入：正式聊天 UI、音频播放、真实屏幕视觉链路分别属于阶段 1、2、4。
- P1-002 已将 Base URL 与能力路由安全持久化；P1-003 已以本机 mock 流验证正式 `chat.stream` Adapter。正式聊天 UI、音频播放和真实屏幕视觉链路仍分别属于阶段 1、2、4。

## 后续修正（2026-08-24 审计）

ADR 的核心决策（能力路由、`api-key` 头、`reasoning_content` 隔离、凭据管理器存 Key）全部仍然有效。以下命名已随实现演进，以代码为准：

1. **能力标识**：本 ADR 列举的 `chat.stream`/`code.assist`/`vision.analyze`/`tts.stream` 是设计期命名。实际写入 `provider_calls.capability` 的值为：`agent.chat`、`agent.session_title`、`vision.single_frame`、`tts.synthesize`、`memory.extraction`、`speech.condense`、`proactive.observation_insight`（`chat.stream` 仅存在于测试）。
2. **路由数量**：当前是四条路由——Agent 推理（code）、视觉、TTS、会话命名。`stt`/`embed` 不走云 Provider（本地 Whisper 与 BGE-M3 Worker）；情绪评估路由随 PAD 系统退役移除。
3. **设置页命名**：「模型编队」已改名「模型与服务」。
4. **Provider 实现范围**：主对话不再由本项目的 `chat.rs` 承担，而是 rig 0.36 内核直连 OpenAI 兼容端点；`chat.rs` 现服务记忆提炼、播报精炼、洞察判断与历史压缩等非流式/半流式场景。
5. **TTS 增加本地引擎**：除 MiMo 云端外新增本地 CosyVoice（`provider = local_cosyvoice`，仅允许 HTTP 回环，显式禁用代理继承）。
