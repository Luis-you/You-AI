# You AI 项目进度

> 本文是项目实际状态的唯一事实源，面向持续 Vibe Coding 和 AI 交接。
> 最后更新：2026-07-27。
> 当前阶段：阶段 0、阶段 1 和阶段 2 已完成；阶段 3 记忆 v1 进行中，P3-001 与 P3-002 已完成。
> 当前可运行状态：Tauri 2 透明置顶桌宠窗口可运行，阿洛娜 4.6 Live2D 已真实渲染；眨眼、温和呼吸、全局鼠标软注意力、口型接口和基础动作/表情已接入。阶段 2 的 PTT、本地 Whisper、音频设备/识别设置、MiMo WAV 播报、打断和真实 RMS 口型均已完成并通过用户验收。P3-001 已建立事实/修订仓储；P3-002 已把受控长期记忆候选接入成功完整回合：本地敏感拒绝优先，Provider 只接收用户原文，候选必须有连续原文证据并在去重后才以原子事务写入。候选失败不影响聊天，拒绝审计不保存候选正文。当前对话仍不会召回或注入长期记忆；BGE-M3、FTS/向量检索和记忆管理 UI 均未接入。

## AI 开发前必读

每次开始开发必须执行：

1. 读取 `README.md`、本文和 `YOU_AI_SOLUTION.md`。
2. 执行 `git status --short --branch` 并检查实际目录。
3. 只选择“下一任务”中的一个小任务实施，除非用户明确扩大范围。
4. 修改前确认相关模块是否真实存在，不按方案目录创建无用空壳。
5. 完成后运行与风险相称的测试，再更新本文。

进度更新规则：

- 只有已经落盘并验证的结果才能标记为“完成”。
- “已设计”“计划采用”“文件夹存在”不等于功能完成。
- 失败尝试写入“问题与结论”，不要伪装成完成。
- 每次更新必须记录日期、变更文件、验证命令和剩余风险。
- 架构变化同步修改 `YOU_AI_SOLUTION.md`，不能只改本文。

## 当前快照

| 项目 | 当前事实 |
|---|---|
| Git | 已初始化，分支 `main`，文档基线已提交并推送 |
| 远程 | `origin = http://192.168.31.234:3000/ovoc/You-AI.git` |
| 应用代码 | Tauri 2 + React + TypeScript 透明置顶桌宠窗口 PoC |
| 构建系统 | pnpm、Vite、Cargo、Tauri CLI |
| 测试 | Rust lib 64/64、Local Model Worker 2/2、P0-008 example 2/2、前端生产构建通过；P3-002 覆盖 v4→v5 迁移保留旧重复项、候选事实/修订/审计原子提交与回滚、规范化去重、无正文拒绝审计、严格证据/阈值及仅用户原文的本机 mock 请求；P2-001 至 P2-004 均已完成自动验证与所需人工验收；8 小时资源采样完成且无崩溃、无持续增长 |
| 当前阶段 | 阶段 0、1、2 已完成；阶段 3 进行中，P3-001 与 P3-002 已完成，P3-003 待开始 |
| 数据库 | SQLCipher + DPAPI 随机 key、迁移框架、`conversations`/`messages` schema v2、`provider_calls` schema v3、schema v5 的 `memory_items`/`memory_versions`/`memory_candidate_audits`；候选接受时事实、修订和审计处于单一事务，拒绝审计只含引用与原因代码；全文、向量和管理 UI 尚未接入 |
| 默认 Live2D | 阿洛娜 4.6；P0-004 参数绑定和 P1-006 对话 Cue 已完成；原始资产有 17 个表情文件，运行时先精选 5 个，完整情绪映射留待阶段 5 |
| AI Provider | MiMo 优先；正式 `chat.stream` Adapter 已完成，本机 mock 流覆盖取消与错误边界。Base URL 与聊天/代码/视觉/TTS 路由随 `settings.json` 持久化；API Key 仍只存 Windows 凭据管理器 |
| 本地模型 | Whisper `large-v3-turbo` Q5_0：CUDA 优先、CPU 回退均已实测；BGE-M3 INT8 ONNX 固定 CPU |

## 已完成

### 项目与文档

- [x] 在 `F:\you_ai` 初始化 Git 仓库，默认分支为 `main`。
- [x] 配置内网远程 `origin`。
- [x] 完成 AI 桌宠总体技术方案。
- [x] 完成 N.E.K.O 参考项目专项评审。
- [x] 建立 README、技术方案和 AI 进度交接文档分层。
- [x] 将私有模型、参考仓库、密钥、运行数据和构建输出加入 `.gitignore`。

### 阶段 1 桌宠骨架

- [x] P1-004：聊天面板接入 MiMo 流式回复，支持取消、错误呈现和已显示文本保留。
- [x] P1-005：最近完整会话可跨重启恢复；上下文预算和完整回合原子落盘已接入。
- [x] P1-006：聊天状态本地驱动 Live2D 的思考、说话和空闲 Cue，并完成真实流式对话人工验收。

### 阶段 2 语音闭环

- [x] P2-001：PTT 与本地 Whisper Worker。
- [x] P2-002：麦克风设备、识别语言与开关。
- [x] P2-003：MiMo WAV 内存播放与打断。
- [x] P2-004：真实音频 RMS 口型，用户人工验收通过。

### 阶段 3 记忆 v1

- [x] P3-001：SQLCipher 事实/修订 schema、创建读取、纠正、软删除、审计与事务测试。
- [x] P3-002：成功回合的受控候选抽取、本地敏感过滤、原文证据校验、规范化去重和无正文审计。

### P0-001 桌面空壳

- [x] 初始化 Tauri 2、React 19、TypeScript、Vite 和 pnpm 工程。
- [x] 实现最小 `get_core_status` Rust IPC，前端可显示核心就绪状态。
- [x] 锁定并验证 Rust 1.97.1 MSVC minimal 工具链。
- [x] `pnpm build` 通过。
- [x] `pnpm tauri build --debug --no-bundle` 通过，生成 `you-ai.exe`。
- [x] `pnpm tauri dev` 成功启动响应正常的原生 WebView2 窗口。
- [x] `cargo test --manifest-path src-tauri/Cargo.toml` 通过，包含 1 个核心状态合约测试。
- [x] 960×640 和最小 720×480 视口无溢出、无浏览器控制台错误。

### P0-002 透明置顶窗口 PoC

- [x] 主窗口改为透明、无边框、始终置顶、无阴影，默认逻辑尺寸 420×640。
- [x] 使用官方 `tauri-plugin-window-state` 保存并恢复位置和尺寸。
- [x] 顶部拖动区域和显式 `startDragging()` 处理器已接入；窗口控制支持最小化和关闭。
- [x] Rust IPC 控制 `set_ignore_cursor_events`，前端显示当前鼠标穿透状态。
- [x] `Ctrl+Shift+Y` 全局快捷键可在鼠标穿透后恢复交互；穿透状态不跨重启持久化。
- [x] 原生 WebView2 在当前机器 DPR 1.5 下验证透明边缘无黑边；浏览器 420×640/DPR 1.5 和 360×520/DPR 1 无溢出。
- [x] 关闭并重启后窗口从 `(534,352)` 恢复到相同位置，启动状态为可点击。

### Live2D 资产

- [x] 解压并校验玛丽偶像 4K 模型。
- [x] 解压并校验玛丽偶像 8K 模型，10 个文件，共 21,601,882 字节。
- [x] 从 N.E.K.O 提取 `mao_pro` 作为本机测试模型。
- [x] 结构化检查三个 `model3.json` 的资源引用，缺失文件为 0。
- [x] 确认玛丽模型有 61 个参数、42 个部件、2 个表情、0 个动作文件。
- [x] 确认玛丽模型需要应用侧显式绑定眨眼和口型参数。
- [x] 确认三个现有 Live2D 模型均允许非商业使用和重新分发，但禁止商业使用。

### 参考研究

- [x] N.E.K.O 稀疏参考工作区固定在 `main@3412ed5`。
- [x] 确认吸收事件/Outbox、记忆证据晋升、Agent 终态保护、主动交流分层和 Live2D fallback 设计。
- [x] 确认不复制其 Python 三服务、ZeroMQ、JSON 多存储和大型插件架构。

### P0-007 SQLite 能力 PoC

- [x] 固定 `rusqlite 0.40.1` 的 SQLCipher vendored OpenSSL 配置与 `sqlite-vec 0.1.9` 静态自动扩展。
- [x] 验证 SQLCipher `cipher_version`、错误 key 拒绝读取、WAL、FTS5、版本化迁移与失败迁移回滚。
- [x] 验证 vec0 向量写入、最近邻查询，以及删除并从事实表重建向量索引。
- [x] 验证加密后的数据库文件不含中文样本文本明文；PoC key 仅编译进测试。
- [x] 在隔离 Cargo 目标目录完成 Tauri debug `--no-bundle` 链接，生成 `you-ai.exe`。

### P0-008 Windows Capture/UIA PoC

- [x] 增加 `windows-capture 2.0.0` 与 Windows UI Automation 依赖；PoC 作为 Cargo `example`，不参与正式 `you-ai` 打包。
- [x] 在每显示器 DPI 感知上下文中枚举显示器、读取物理坐标，并捕获启动时前台窗口的一帧 BGRA8 数据。
- [x] 截图只在回调内存缓冲中统计尺寸、字节数和非零字节数，不保存图像、不输出像素、不联网。
- [x] UIA 只读取 `IsPassword`、非密码节点的控件类型和边界；不读取名称、值、帮助文本或 Automation ID。
- [x] 临时空 Windows 密码框实测识别到 1 个密码控件，输出仅为计数和 `password_controls_redacted=true`。
- [x] 前端构建与隔离 Tauri debug `--no-bundle` 构建通过，正式产物为 `you-ai.exe`。
- 后续待验证：当前机器只枚举到 1 块物理显示器；第二显示器（含负坐标或不同 DPI）的实际抓帧/坐标验收不阻塞本 PoC 完成。

### P0-009 阶段 0 ADR 汇总

- [x] 建立 `docs/adr/` 目录、索引和 ADR 模板；规则为"只固化已有实测结论的决策"。
- [x] ADR-0001：Tauri 2 + Rust 模块化单体与透明置顶桌宠窗口（P0-001/P0-002）。
- [x] ADR-0002：Cubism Core 5 + PixiJS 与应用侧 Manifest 参数绑定（P0-003/P0-004）。
- [x] ADR-0003：能力路由的 MiMo Provider Adapter、`reasoning_content` 隔离与凭据管理器密钥存储（P0-005）。
- [x] ADR-0004：Whisper `large-v3-turbo` Q5_0 CUDA 优先/CPU 回退与 BGE-M3 INT8 ONNX CPU 基线（P0-006）。
- [x] ADR-0005：SQLCipher + FTS5 + `sqlite-vec` 静态扩展与索引可重建原则（P0-007）。
- [x] ADR-0006：Windows Graphics Capture + UIA 只读脱敏摘要与回退帧禁上传约束（P0-008）。
- [x] 每份 ADR 均包含实测证据、被拒替代方案和剩余风险；阶段 0 退出条件（所有高风险依赖有实测结论或替代方案）已满足。

## 正在进行

阶段 3 正在进行。`P3-001` 与 `P3-002` 已完成；当前可自动写入受控候选，但不会召回、注入或展示长期记忆，下一项为 `P3-003`。

## 下一任务

严格按优先级推进。一次默认只执行一个任务。

| ID | 优先级 | 任务 | 交付物 | 完成条件 |
|---|---|---|---|---|
| P3-003 | P0 | 中文关键词检索基线 | 在取得数据库迁移确认后，增加可评测的中文查询扩展/分词与 FTS 索引 | 不把 `unicode61` 英文命中视为中文检索完成；不接入 BGE-M3、对话注入或管理 UI |

推荐下一步：`P3-003` 中文关键词检索基线。先确认迁移范围，再为中文事实设计可离线评测的查询扩展或分词与 FTS 策略；不得在该任务中提前接入 BGE-M3、自动对话注入或记忆管理 UI。

### 阶段 1 任务清单（桌宠骨架）

目标：把阶段 0 的 PoC 结论组装为第一个可日常使用的文本聊天桌宠。范围内不含语音（阶段 2）、长期记忆（阶段 3）、屏幕感知接入对话（阶段 4）、情绪引擎（阶段 5）和代码代理（阶段 6）；不接入 Whisper/BGE Worker。阶段退出条件：设置可持久化、Provider 故障不崩溃、Live2D 连续运行 8 小时。

| ID | 优先级 | 任务 | 交付物 | 完成条件 |
|---|---|---|---|---|
| P1-001 | P0 | 正式存储骨架 | SQLCipher 数据库、DPAPI key 生命周期、迁移框架、`conversations`/`messages` schema | 已完成：随机 key 经 DPAPI 包装并跨重启解封；消息顺序稳定；消息写入与会话更新时间同事务；v1 到 v2 迁移保留原顺序；数据库文件无明文 |
| P1-002 | P0 | Provider 配置持久化 | Base URL、默认模型、能力编队选择落盘 | 已完成：schema v2 分别保存聊天/代码/视觉/TTS 路由；旧 `selectedModel` 自动迁移；Key 只存凭据管理器且失败可回滚；落盘失败不修改内存；损坏警告在成功保存后清除 |
| P1-003 | P0 | Chat Provider Adapter 正式化 | `chat.stream` 能力适配器与调用记录 | 已完成：异步 SSE、取消、超时、有界重试、400/401/429/5xx 归一化和 `Retry-After`；`reasoning_content` 不暴露、不持久化；schema v3 调用记录仅保存元数据；HTTP 200 无最终 `content` 判失败 |
| P1-004 | P0 | 聊天 UI 与流式回复 | 桌宠窗口聊天界面 | 已完成：流式渲染、取消和错误提示可用；Provider 故障不崩溃并保留已显示文本；私人对话回复不做跨会话缓存 |
| P1-005 | P0 | Conversation Coordinator 雏形 | 回合编排、上下文预算、会话落盘 | 已完成：最近消息按约 3072 token 预算组装；最近完整会话跨重启恢复已人工验证；取消/超时/失败不留下孤儿回合 |
| P1-006 | P1 | Live2D 对话状态联动 | `speaking`/`thinking`/`idle` Avatar Cue | 已完成：聊天状态切换驱动思考姿态与说话口型/点头，真实流式对话可视验证通过；渲染循环不调用 LLM；完成、取消和错误回退 `idle`；不含情绪引擎 |
| P1-007 | P1 | 阶段 1 验收 | 8 小时长稳与故障注入回归记录 | 已完成：97 个 5 分钟间隔样本完整覆盖 8 小时，进程未退出；工作集 59.64→59.76 MiB、私有内存 10.93→10.83 MiB、句柄 408→397、线程 26→22；即时回归覆盖超时、取消、401/429/5xx、重试和配置/会话持久化 |

### 阶段 2 任务清单（语音闭环）

| ID | 优先级 | 任务 | 交付物 | 完成条件 |
|---|---|---|---|---|
| P2-001 | P0 | PTT 输入与本地 Whisper Worker | 用户主动触发的 PCM 采集、受控 Local Model Worker IPC 和转写结果回填 | 已完成：仅 PTT 时采集；原始音频不落盘、不上传；CUDA/CPU、Worker 错误和真实麦克风中文转写均已验证 |
| P2-002 | P0 | 音频设备与识别设置 | 设置窗口中的麦克风设备、识别语言和麦克风启用开关，持久化后供 PTT 使用 | 已完成：用户已验收设备选择、跨窗口生效、自动识别及关闭麦克风路径；不接入 TTS 或常驻监听 |
| P2-003 | P0 | TTS 基础播放 | MiMo 非流式 WAV、内存播放、默认关闭开关与打断 | 已完成：本机 mock 自动验证与用户人工验收均通过；不接入流式 PCM、音色克隆或常驻监听 |
| P2-004 | P1 | 真实音频能量口型 | Web Audio 的 RMS/包络接入现有 Live2D 口型参数 | 已完成：真实语音强弱、静音段与停止归零已由用户人工验收；不新增云端调用、麦克风监听或音色能力 |

### 阶段 3 任务清单（记忆 v1）

| ID | 优先级 | 任务 | 交付物 | 完成条件 |
|---|---|---|---|---|
| P3-001 | P0 | 记忆存储基础 | schema v4 的事实/修订表与事务仓储 | 已完成：迁移重开、创建读取、纠正历史、软删除过滤、失败回滚和 SQLCipher 无明文均通过测试 |
| P3-002 | P0 | 记忆候选与敏感过滤 | 结构化候选、规则过滤和写入边界 | 已完成：仅处理成功已落盘回合；本地敏感拒绝优先、原文证据/阈值/去重后原子写入；拒绝审计无正文 |
| P3-003 | P0 | 中文关键词检索基线 | 可评测的中文查询扩展/分词与 FTS 索引 | 未开始：不得把 `unicode61` 英文命中视为中文检索完成 |
| P3-004 | P0 | BGE-M3 与混合检索 | 本地嵌入 Worker、vec 索引和混合召回 | 未开始：向量为可重建派生数据；本地失败时只降级，不上传记忆 |
| P3-005 | P0 | 记忆上下文与冲突处理 | 有引用和 token 预算的 Context Pack | 未开始：只注入相关有效版本，纠正后的旧事实不得作为当前事实返回 |
| P3-006 | P1 | 记忆管理与彻底删除 | 查看、纠正、导出、删除和索引重建 UI | 未开始：彻底删除后正文和派生索引残留率为零 |
| P3-007 | P1 | 阶段 3 验收 | 跨重启召回、纠错、删除和重建报告 | 未开始 |

任务默认按 ID 顺序执行，一次只做一个；每项完成后按交接模板更新本文。

### P0-005 执行准备

- 范围仅限 Provider 连通性 PoC：不接入正式聊天 UI、不写入记忆库、不上传屏幕或音色克隆素材。
- 已按文本、视觉、TTS 与错误边界完成验证；每项记录实际模型 ID、请求/响应格式、流式、首包/完成延迟与错误类别。服务未公开限流或价格头，未为测试而刻意触发 429。
- 配置只从用户提供的本地环境变量或系统密钥存储读取；不得把 API Key、完整请求内容或音频写入仓库和进度文档。
- 交付物预定为独立 smoke test、可脱敏的能力记录和失败/降级结论；Provider 未知或不可用时保持功能关闭。
- 已确认 API Base URL 为 `https://api.xiaomimimo.com/v1`，`GET /v1/models` 返回 `mimo-v2.5`、`mimo-v2.5-asr`、`mimo-v2.5-pro`、`mimo-v2.5-tts`、`mimo-v2.5-tts-voiceclone`、`mimo-v2.5-tts-voicedesign`。该结果只证明模型列表可访问，不证明具体能力、流式或价格。
- 文本 smoke test 已通过，模型为 `mimo-v2.5`、端点为 `POST /v1/chat/completions`、鉴权头为 `api-key`。普通请求 HTTP 200，观测完成延迟约 3.6–4.8 s；SSE HTTP 200，首段生成内容约 0.8–2.9 s，正常以 `[DONE]` 结束。响应的 `reasoning_content` 与最终 `content` 分离；低 token 上限可能只返回推理而不返回最终内容。客户端在首段生成内容后关闭连接可取消流；假 Key 返回 HTTP 401，应归类为鉴权失败。测试仅输出脱敏指标，未记录 Key 或文本。
- 视觉 smoke test 已通过，模型为 `mimo-v2.5`、端点与鉴权方式同文本调用。消息采用 OpenAI 兼容的 `image_url` 数据 URI 加文本指令；脚本在内存生成 PNG，不读取屏幕或用户文件。一次通过样本为 HTTP 200、完成延迟 8.09 s、usage 346/430/776（prompt/completion/total），最终 `content` 通过 6/6 图形语义校验。响应仍含 `reasoning_content`，只能使用最终 `content`；测试不输出图片、请求体或回答正文。此结果仅证明云端视觉输入格式，不代表屏幕捕获或敏感信息过滤已完成。
- TTS smoke test 已通过，模型为 `mimo-v2.5-tts`、端点与鉴权方式同文本调用。固定无敏感文本以预置音色“冰糖”请求：非流式 `audio.format=wav` 返回 `choices[0].message.audio` 中的 Base64 WAV，一次样本 HTTP 200、1.70 s、176,684 字节、usage 137/25/162；流式 `audio.format=pcm16` 返回 SSE `delta.audio`，首音频约 0.70 s、正常完成 14 个音频事件。客户端在首个音频事件后关闭连接可立即停止本地接收；不能据此认定云端已物理取消。音频未播放、未写盘，音色克隆未使用。
- Provider 边界 smoke test 已通过：错误 Key 为 HTTP 401；无效模型为 HTTP 400，JSON 仅含 `error.code` 与 `error.message`。`GET /models` 与 400 响应均未返回 `Retry-After`、限流或请求追踪头。正式 Adapter 必须通用处理未来的 HTTP 429 与可选 `Retry-After`；不通过高频请求人为验证 429。
- 系统托盘和桌宠齿轮均打开独立、可缩放的“阿洛娜的房间”设置窗口。该窗口按形象、模型编队、桌面交互、屏幕感知、声音、隐私与数据导航；未接入模块只展示真实状态，不提供无效开关。
- 设置入口提供自动模型列表和按能力划分的模型路由；Base URL 与聊天/代码/视觉/TTS 路由持久化在 `settings.json`。API Key 保存于 Windows 凭据管理器；若通过环境变量临时注入 Key，界面明确提示其仅对本次运行有效。TTS 路由仅表示协议已验证，不表示已接入播放；本项目不设置月度费用硬上限，费用由用户自有渠道管理。

## 阶段状态

| 阶段 | 状态 | 说明 |
|---|---|---|
| 0 风险 PoC | 已完成 | P0-001 至 P0-009 全部完成；决策固化于 `docs/adr/`；双显示器实测为后续验证项 |
| 1 桌宠骨架 | 已完成 | P1-001 至 P1-007 已完成；8 小时 Live2D 长稳与 Provider 故障回归通过 |
| 2 语音闭环 | 已完成 | P2-001 至 P2-004 均已完成并通过人工验收 |
| 3 记忆 v1 | 进行中 | P3-001 存储基础与 P3-002 受控候选写入已完成；待 P3-003 中文关键词检索基线 |
| 4 屏幕理解 | 未开始 | 依赖 Capture/UIA PoC |
| 5 情绪与主动性 | 未开始 | 依赖基础对话、记忆和 Avatar |
| 6 代码代理 | 未开始 | 依赖 Policy/Tool Worker 设计落地 |
| 7 巩固与发布 | 未开始 | 依赖前述阶段完成 |

## 已冻结约束

以下决策在出现实测证据前不应随意修改：

- Tauri 2 + Rust 模块化单体。
- 主窗口透明、无边框、始终置顶，位置/尺寸由官方窗口状态插件恢复；鼠标穿透默认关闭且不跨重启持久化，`Ctrl+Shift+Y` 作为恢复热键。
- React + TypeScript 前端。
- SQLite/SQLCipher 单一事实源；固定 `rusqlite 0.40.1` 的 SQLCipher vendored OpenSSL 构建与 `sqlite-vec 0.1.9` 静态自动扩展。WAL、版本化迁移和 vec0 索引重建已验证；FTS5 `unicode61` 不提供中文分词，阶段 3 必须单独处理。
- 两个隔离 Worker：本地模型和工具执行。
- 本地模型基线：P2-001 的 PTT 以独立 `local-model-worker.exe` 处理：主进程向 stdin 发送受长度限制的 16 kHz PCM 二进制协议，Worker 直接调用 Whisper DLL，原始音频不落盘。CUDA 后端必须同时满足可用显存至少 1.5 GiB 和 `ggml-cuda.dll` 实际加载；否则返回 CPU/8 线程结果。Worker 协议错误或超时不退出 UI。P2-002 允许从设置中选择系统默认/指定麦克风及中文/自动识别；常驻策略与 BGE-M3 并发调度留待后续子项。
- Provider 按能力路由，不在领域层写死 MiMo SDK 或单一“默认大模型”；聊天/代码、视觉、TTS、STT、嵌入必须分别声明 Provider、模型和验证状态。系统托盘和标题栏均打开同一独立设置窗口，当前 Base URL/默认模型与鼠标穿透可在此管理，API Key 仅存 Windows 凭据管理器。
- 本项目不设置 MiMo 月度费用硬上限，费用由用户自有渠道管理；正式 Provider Adapter 仍须记录 token、延迟、失败类别，并在未来收到 429 时尊重 `Retry-After`。
- 默认屏幕感知关闭，首次启动引导选择。
- P0-008 使用 Windows Graphics Capture + UI Automation；PoC 启动时启用每显示器 DPI 感知，且只在内存中保留单帧统计。目标系统不支持辅助窗口排除 API 时，诊断明确标记回退；该回退帧不得进入未来上传链路。
- 音色克隆关闭。
- 代码代理首发 L3，高风险操作确认。
- 阿洛娜 4.6 是当前默认 Live2D 模型；P0-004 已完成应用侧参数、动作、表情和软注意力绑定。视线逐帧控制在本地，后续 LLM 仅输出低频 attention mode。
- 阿洛娜 4.6 为用户拥有完整权利的默认 Live2D 资产，可由 Git 追踪。
- 原始截图和音频默认不落盘。

修改冻结约束需要：实测问题、替代方案、影响范围、迁移成本和 ADR。

## 阻塞与待确认

| ID | 事项 | 影响 | 当前处理 |
|---|---|---|---|
| B-001 | MiMo 未在 API 响应公开价格、限流或请求追踪头 | 可观测性限制，不阻塞阶段 0 | 已验证 400/401 错误结构；正式 Adapter 通用处理 429 与可选 `Retry-After`，不人为施压验证 |
| B-002 | MiMo 预置音色发布授权与音色克隆数据政策未知 | 阻塞语音发布 | 首版保持 Adapter，克隆关闭 |
| B-003 | 月度 API 预算 | 不设置项目硬上限 | 用户明确费用由自有渠道管理；后续对外发布再评估可选预算保护 |
| B-004 | Live2D 资产权利 | 影响发行范围 | 用户确认阿洛娜 4.6 拥有完整权利 |
| B-005 | Cubism Core 5 依赖的发布授权需持续核验 | 影响包含 Core 的发布包 | P0-003 已用 Core 5 验证 MOC3 v5；发布前复核官方协议 |
| B-006 | Whisper/BGE-M3 最终量化规格未知 | 已解决 | P0-006 已冻结 Whisper CUDA 优先/CPU 回退和 BGE-M3 CPU 规格；P2-001 已接入 Whisper，BGE-M3 留待阶段 3 |
| V-001 | 双显示器实测 | 后续验证项，不阻塞 P0-008 | 已验证每显示器 DPI 代码路径、单屏物理坐标和负坐标纯单测；连接第二显示器后执行同一 PoC |
| B-007 | `sqlite-vec` 与 SQLCipher 的 Windows 打包兼容性未知 | 已解决 | P0-007 已完成 SQLCipher、FTS5、vec0、迁移与隔离 Tauri debug 包链接验证 |

## 本地资产清单

| 资产 | 路径 | 状态 |
|---|---|---|
| 阿洛娜 4.6 | `assets/live2d/arona-4-6/` | P0-004 当前默认；引用完整、用户拥有完整权利、可由 Git 追踪 |
| N.E.K.O 源码 | `.reference/N.E.K.O/` | `main@3412ed5`、Git 忽略 |

## 已知清理项

- `.reference/N.E.K.O-metadata-cache/` 是首次稀疏克隆失败留下的约 10.25 MB 缓存。它已被 Git 忽略且不影响开发；删除前需要用户确认。
- 用户已手动清理 `assets/live2d/mari-idol-4k/`、`assets/live2d/mari-idol-8k/`、`assets/live2d/neko-mao-pro/` 与根目录 `阿洛娜4.6版本.zip`；已核对当前仅保留阿洛娜 4.6 资产且代码引用正常。

## 变更记录

### 2026-07-26

- 初始化本地 Git 仓库和 `origin`。
- 完成最终架构研究并整理为 `YOU_AI_SOLUTION.md`。
- 解压、校验并隔离 4K/8K 玛丽模型。
- 引入 N.E.K.O `mao_pro` 作为本地测试资产。
- 固定 N.E.K.O 参考代码版本并完成专项评审。
- 新增 `README.md` 和本进度文档。
- 记录三个 Live2D 模型“允许非商业使用和重新分发、禁止商业使用”的授权结论。
- 完成 P0-001：Tauri 2 + React + TypeScript 桌面空壳、Rust IPC、前端与原生构建及窗口验收。
- 完成 P0-002：透明无边框置顶窗口、拖动和窗口控制、鼠标穿透与全局恢复热键、窗口状态恢复；完成 DPR 1/1.5 响应式和重启验收。
- 将 P0-003 首选模型切换为 N.E.K.O `mao_pro`；模型渲染尚未开始。
- 完成 P0-003：将默认模型切换为阿洛娜 4.6，使用 Cubism Core 5、PixiJS 和 pixi-live2d-display 完成真实 WebGL 渲染；浏览器验收模型非空白，当前固定 60 FPS。
- 完成 P0-004：建立应用侧阿洛娜 Manifest，生成 ASCII 运行时资产副本，绑定眨眼、呼吸、全局鼠标软注意力、口型接口、Idle 和基础表情；原生 Tauri 调试包实测正常渲染。
- 开始 P0-005：验证 MiMo `GET /v1/models`；新增 Windows 凭据管理器保存 API Key、系统托盘设置入口、MiMo Base URL/默认模型设置和自动模型列表。
- 完成 P0-005 设置子项：Provider 设置后端、Control Deck 设置面板和托盘入口已构建通过；临时环境变量 Key 与凭据管理器 Key 在界面中明确区分，避免误以为临时配置已持久化。
- 重做 P0-005 设置子项：将叠层 Control Deck 改为独立的“阿洛娜的房间”窗口；以能力编队展示对话/代码、视觉、TTS、STT、记忆嵌入的独立状态，未验证能力保持不可用而非伪造可配置。
- 修复 P0-005 设置窗口：Tauri Capability 已覆盖 `settings` 窗口，恢复其调用 Provider IPC 的权限；设置内容改为窗口内滚动，避免全局桌宠窗口禁滚动规则阻塞模型配置。
- 修复 P0-005 凭据存储：`keyring` 显式启用 `windows-native`，避免 Windows 上退回进程内 mock 存储；保存 API Key 后立即从 Windows 凭据管理器回读校验，失败将返回明确错误而不再继续请求模型。
- 完成 P0-005 文本 smoke test：新增 `scripts/mimo-text-smoke.ps1`，验证 `mimo-v2.5` 的普通请求、SSE、客户端取消和 401 鉴权分类；请求使用 MiMo 的 `api-key` 头，脚本只输出延迟、状态、usage 和字段统计。
- 完成 P0-005 视觉 smoke test：新增 `scripts/mimo-vision-smoke.ps1`，用内存生成的无敏感 PNG 验证 `mimo-v2.5` 的 `image_url` 数据 URI 输入和最终 `content` 语义；实测 HTTP 200、6/6 语义校验通过，不读取屏幕、不写入图片或模型正文。
- 完成 P0-005 TTS smoke test：新增 `scripts/mimo-tts-smoke.ps1`，验证 `mimo-v2.5-tts` 的预置音色非流式 WAV、PCM16 SSE 首音频和客户端关闭连接取消；音频只在内存中校验，不播放、不落盘，未使用音色克隆。
- 完成 P0-005 Provider 边界 smoke test：新增 `scripts/mimo-provider-boundary-smoke.ps1`，验证错误 Key 的 401、无效模型的 400 与 `error.code`/`error.message` 结构；服务未公开限流/价格/追踪头，未人为触发 429。用户明确不设置项目月度费用硬上限。
- 完成 P0-006：下载并校验 Whisper `large-v3-turbo` Q5_0 与 BGE-M3 INT8 ONNX；新增可复现的安装与基准脚本。Ryzen 7 H 260 CPU 上两次完整运行中，Whisper 对 11 秒公开样本的独立进程转写为 10.91–11.57 秒、峰值 808.3–808.8 MiB；BGE-M3 batch 1 中位推理为 14.12–15.01 ms、batch 8 为 75.40–75.77 ms，首次会话加载约 4.8 秒。Whisper CUDA 12.4 运行时在 RTX 5060 Laptop（compute capability 12.0）上完成同一转写为 1.49 秒，成为默认加速路径。
- 完成 P0-007：固定 `rusqlite 0.40.1` SQLCipher vendored OpenSSL 与 `sqlite-vec 0.1.9`，新增可复现存储 PoC 脚本。错误 key 读取失败、WAL、FTS5、版本化迁移/回滚、vec0 最近邻与索引重建均通过；隔离 Cargo 目标目录生成 Tauri debug `you-ai.exe`。当前 FTS5 `unicode61` 仅证明英文关键词能力，中文分词留待阶段 3。
- 完成 P0-009：新建 `docs/adr/`（索引 + ADR-0001 至 ADR-0006），将阶段 0 已验证的桌面外壳、Live2D、MiMo Provider、本地模型、存储和屏幕感知决策固化为 ADR，每份含实测证据、被拒替代方案和剩余风险；阶段 0 标记为已完成。
- 规划阶段 1：在"下一任务"新增桌宠骨架任务清单 P1-001 至 P1-007（存储骨架、配置持久化、Chat Adapter、聊天 UI、Coordinator、Live2D 联动、8 小时长稳验收）。
- 完成 P1-001：新增 `src-tauri/src/storage/` 正式存储骨架——SQLCipher 加密数据库、DPAPI 随机 key、版本化迁移与会话仓储；schema v2 增加会话内消息序号，仓储写入改为事务，修复同毫秒消息乱序和失败后半写入。
- 完成 P1-002：新增 `src-tauri/src/settings.rs`，Base URL 与聊天/代码/视觉/TTS 路由持久化到 schema v2 `settings.json`；旧 `selectedModel` 自动迁移；保存采用落盘后更新内存，API Key 在 JSON 失败时回滚，损坏警告在成功保存后清除。
- 完成 P1-004：聊天面板接入 `start_chat_stream`，提供流式气泡、停止、错误归一化提示和请求并发保护；真实 MiMo 回合已由用户从 UI 发起验证。
- 完成 P1-005：新增 `conversation.rs` 与 `load_recent_chat` IPC；最近完整会话启动时恢复。Coordinator 按约 3072 token 预算选取最近完整上下文，且不会以助手消息开头；单条超预算输入被拒绝。模型成功后才以单一 SQLCipher 事务保存用户/助手消息；取消、超时或失败不落盘，持久化失败保留界面回复并提示。用户已关闭并重启程序，实机确认最近会话恢复。
- 完成 P1-006：新增 `thinking`、`speaking`、`idle` Avatar Cue。发送后先以 `Param7` 和 `ParamBodyAngleX` 显示思考姿态；首个流式文本到达后以 `ParamMouthOpenY` 和轻微点头显示说话；完成、取消或失败均回到 `idle`。用户在真实 MiMo 流式对话中人工确认三态可见。已核对原始模型资产包含 17 个表情文件；当前运行时只精选 5 个，完整的情绪语义映射留待阶段 5。
- 开始 P1-007：新增 `scripts/run-p1-007-soak.ps1`，对当前桌宠进程每 5 分钟采样工作集、私有内存、CPU、句柄和线程数，持续 8 小时；结果写入 LocalAppData 的诊断目录，不记录窗口内容、对话、截图或 Key。已启动当前进程的实际监控，并重新执行 cargo test --all-targets --offline（38 个库测试 + 2 个 P0-008 测试）和 pnpm build；长稳结论待采样结束。
- 完成 P1-007：监控写入 97 个样本并以 `completed` 结束，完整覆盖 8 小时；期间进程未退出。工作集仅 59.64→59.76 MiB，私有内存 10.93→10.83 MiB，句柄 408→397，线程 26→22，无持续增长。现有全量回归覆盖 Provider 的取消、超时、401/429/5xx、重试和隐私边界；P1-002/P1-005 的配置与会话跨重启验证继续有效。阶段 1 标记完成。

### P0-002 任务交接

```text
任务 ID：P0-002
状态：完成
日期：2026-07-26
目标：交付透明、置顶、可拖动、可点击、可切换鼠标穿透并可恢复的桌宠窗口 PoC。
变更文件：src-tauri/src/lib.rs、src-tauri/tauri.conf.json、src-tauri/capabilities/default.json、src/App.tsx、src/App.css、package.json、pnpm-lock.yaml、src-tauri/Cargo.toml、src-tauri/Cargo.lock、README.md、YOU_AI_SOLUTION.md。
关键决策：使用官方 window-state 插件保存位置/尺寸；穿透状态只保存在运行时；使用 Ctrl+Shift+Y 作为全局恢复热键；按钮使用 lucide-react 图标。
验证命令与结果：pnpm build 通过；pnpm tauri build --debug --no-bundle 通过；cargo test --manifest-path src-tauri/Cargo.toml 通过（2 个测试）；pnpm audit --prod 无已知漏洞；原生 WebView2 透明/置顶/按钮/穿透恢复/重启位置恢复通过；浏览器 420×640 DPR 1.5 与 360×520 DPR 1 无溢出且无控制台错误。
未解决问题：当前机器未切换到第二块不同 DPI 显示器；自动化拖动 API 未能独立报告坐标变化，但显式 startDragging() 已接入，系统窗口移动模式验证了位置持久化链路。
建议下一任务：P0-003，加载本地 N.E.K.O `mao_pro` Live2D 模型并建立资源错误诊断。
```

## AI 任务交接模板

每次完成编码任务后，在本文追加或更新以下信息：

```text
任务 ID：
状态：完成 / 部分完成 / 阻塞
日期：YYYY-MM-DD
目标：
变更文件：
关键决策：
验证命令与结果：
未解决问题：
建议下一任务：
```

### P0-003 任务交接

```
任务 ID：P0-003
状态：完成
日期：2026-07-26
目标：加载阿洛娜 4.6 本地 Live2D 模型并建立资源错误诊断。
变更文件：vite.config.ts、index.html、src/components/Live2DCanvas.tsx、src/App.tsx、src/App.css、package.json、pnpm-lock.yaml、.gitignore、README.md、YOU_AI_SOLUTION.md、PROJECT_PROGRESS.md。
关键决策：使用 Cubism Core 5 支持 MOC3 v5；开发时由 Vite 提供私有资产，构建时复制到本机产物；Pixi 共享 ticker 负责绘制；启用 preserveDrawingBuffer 以稳定透明画布验收。
验证命令与结果：pnpm build 通过；cargo test --manifest-path src-tauri/Cargo.toml 通过（2 个测试）；pnpm tauri build --debug --no-bundle 通过；浏览器 420×640 画布有 18,551 个非透明像素，模型比例正确，当前固定 60 FPS。
未解决问题：无；原模型 JSON 未声明 EyeBlink、LipSync 或 Motion Group 的问题已在 P0-004 通过应用侧 Manifest 解决。
建议下一任务：P0-005，验证 MiMo 文本、视觉与 TTS Provider 的实际能力和费用。
```

### P0-004 任务交接

```text
任务 ID：P0-004
状态：完成
日期：2026-07-26
目标：在不修改阿洛娜原始资产的前提下，建立运行时 Manifest 并绑定眨眼、呼吸、视线、口型、Idle 和基础表情。
变更文件：src/live2d/aronaManifest.ts、src/components/Live2DCanvas.tsx、vite.config.ts、src-tauri/tauri.conf.json、src-tauri/build.rs、src/App.tsx、README.md、YOU_AI_SOLUTION.md、PROJECT_PROGRESS.md。
关键决策：构建时只生成 ASCII 路径的运行时副本并重写 model3.json 引用；原始模型资产保持不变。CSP 的 connect-src 显式包含 self；build.rs 监视 dist，确保桌面包更新时重新嵌入前端资源。视线采用本地软注意力，后续 LLM 只允许低频切换 attention mode。
验证命令与结果：pnpm build 通过；cargo test --manifest-path src-tauri/Cargo.toml 通过（2 个测试）；pnpm tauri build --debug --no-bundle 通过；启动 src-tauri/target/debug/you-ai.exe 后视觉验收“Live2D 就绪”且模型非空白。
未解决问题：口型接口已接收 0 到 1 的语音能量值，待 P0-005/P2 的 TTS 音频管线提供实际输入。
建议下一任务：P0-005，验证 MiMo Provider 连通性，记录文本、视觉和 TTS 的模型 ID、流式、延迟、限流与费用。
```

### P0-005 设置子项交接

```text
任务 ID：P0-005（设置与模型发现子项）
状态：部分完成
日期：2026-07-26
目标：提供可从系统托盘进入的统一设置入口，安全配置 MiMo 并自动读取账户模型列表；将已存在的鼠标穿透收拢到同一入口。
变更文件：src-tauri/src/lib.rs、src-tauri/Cargo.toml、src-tauri/Cargo.lock、src/App.tsx、src/components/SettingsWindow.tsx、src/App.css、src-tauri/build.rs、PROJECT_PROGRESS.md、README.md、YOU_AI_SOLUTION.md。
关键决策：API Key 只通过 keyring 写入 Windows 凭据管理器；运行进程环境变量仅作临时调试回退并在 UI 中标识。托盘和标题栏齿轮均打开同一个独立、可缩放的设置窗口；既有鼠标穿透开关也已纳入。设置以能力编队而非单一默认 LLM 呈现，未实测能力不提供无效配置。Base URL 和默认模型暂不持久化，避免在 Provider 能力结论前引入额外运行时配置层。
验证命令与结果：pnpm build 通过；cargo test --manifest-path src-tauri/Cargo.toml 通过（2/2）；pnpm tauri build --debug --no-bundle 通过，生成 src-tauri/target/debug/you-ai.exe。
未解决问题：该子项完成时尚未有正式聊天界面；后续独立 smoke test 已完成文本、视觉和 TTS 协议验证。限流与费用仍未验证。用户需在设置面板中输入 Key 并点击“连接并更新模型”后，才会将 Key 安全保存并获得跨重启配置。
建议下一任务：继续 P0-005，验证限流、费用和月度预算，再决定是否进入正式聊天 UI。
```

### P0-005 Provider 连通性子项交接

```text
任务 ID：P0-005（MiMo Provider 连通性）
状态：完成
日期：2026-07-26
目标：验证 MiMo 的文本、流式取消、视觉输入、TTS 与 Provider 错误边界，不接入正式聊天、播放或屏幕采集。
变更文件：scripts/mimo-text-smoke.ps1、scripts/mimo-vision-smoke.ps1、scripts/mimo-tts-smoke.ps1、scripts/mimo-provider-boundary-smoke.ps1、src/components/SettingsWindow.tsx、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md、README.md。
关键决策：MiMo 使用 api-key 请求头。mimo-v2.5 的 reasoning_content 绝不进入 UI、记忆、日志或工具输入；只有最终 content 可用。视觉测试图必须在内存生成。TTS 只使用固定文本和预置音色：非流式 WAV 用于一次性验证，流式 PCM16 用于低延迟播放；客户端关闭连接只保证本地停止接收。禁止音色克隆和任何音频落盘。用户明确不设置项目月度费用硬上限；不得为测试而高频施压触发 429。
验证命令与结果：mimo-text-smoke.ps1 已验证普通 HTTP 200、SSE、客户端关闭流取消和错误 Key 的 401。mimo-vision-smoke.ps1 已验证 mimo-v2.5 接收 PNG data URI，HTTP 200 且 6/6 图形语义校验通过；一次成功样本的完成延迟为 8.09 s、usage 为 346/430/776。mimo-tts-smoke.ps1 已验证 mimo-v2.5-tts：WAV 响应为 176,684 字节，PCM16 SSE 首音频约 0.70 s，首块后取消时本地立即停止接收。mimo-provider-boundary-smoke.ps1 已验证无效模型 HTTP 400 的 error.code/error.message；正常和 400 响应均无 Retry-After、限流或追踪头。脚本均仅输出脱敏指标。
未解决问题：预置音色发布授权与音色克隆数据政策仍待确认。真实屏幕捕获、压缩、黑名单和敏感控件过滤不属于本子项，仍由 P0-008/阶段 4 负责；音频播放、设备处理、打断和口型同步属于阶段 2。正式 Adapter 仍须通用处理未来 429 与可选 Retry-After。
建议下一任务：P0-006，本机 Whisper/BGE-M3 基准，冻结量化与并发加载规格。
```

### P0-006 任务交接

```text
任务 ID：P0-006
状态：完成
日期：2026-07-26
目标：在目标机器上验证本地 Whisper 和 BGE-M3 的可用量化、CPU 延迟、内存与故障降级边界。
变更文件：scripts/setup-p0-006-bench.ps1、scripts/bge-m3-bench.py、scripts/run-p0-006-bench.ps1、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：Whisper 固定为 large-v3-turbo Q5_0，目标机器优先 CUDA、可用显存低于 1.5 GiB 或探测失败时回退 CPU/8 线程；BGE-M3 固定为 INT8 ONNX CPU/8 intra-op 线程。模型按需加载；PTT 期间不并发运行向量推理。若本地模型加载失败，保持文本输入和 FTS 关键词检索，不自动发送本地语音或记忆内容给云端。
验证命令与结果：环境为 AMD Ryzen 7 H 260（8C/16T）、31.29 GiB RAM、RTX 5060 Laptop GPU（8151 MiB VRAM；采样时 2897 MiB 空闲）、F 盘空闲 445.52 GiB；ONNX Runtime 仅报告 CPUExecutionProvider。运行 setup-p0-006-bench.ps1 后校验 SHA-256；运行 run-p0-006-bench.ps1 两次。Whisper 对 11 秒公开 JFK WAV 的独立进程完整转写为 10,911.00–11,574.19 ms、峰值工作集 808.3–808.8 MiB，结果通过固定短语校验。BGE-M3 产出 1024 维单位向量；batch 1 中位 14.12–15.01 ms、batch 8 中位 75.40–75.77 ms。第一次模型会话加载约 4.8 s，重跑受文件缓存影响为 0.81–2.87 s；独立进程峰值工作集为 868.7–1086.2 MiB。已校验 CUDA 12.4 预编译包 SHA-256；其在 RTX 5060（compute capability 12.0）上完成同一转写为 1,486.59 ms、进程峰值工作集 404.6 MiB，运行日志确认 573.45 MiB 模型载入 CUDA。
未解决问题：结果不是常驻 Worker 的首段流式延迟；长音频、打断和显存竞争策略待阶段 2 的真实音频管线验证。BGE-M3 的 GPU 加速不在首版范围。
建议下一任务：P0-007，验证 SQLCipher、FTS5、sqlite-vec 与 Windows 打包兼容性；不要在该任务前实现正式长期记忆库。
```

### P0-007 任务交接

```text
任务 ID：P0-007
状态：完成
日期：2026-07-26
目标：验证 SQLCipher、FTS5、版本化迁移和 sqlite-vec 能否在 Windows Tauri 打包环境共同工作。
变更文件：src-tauri/Cargo.toml、src-tauri/Cargo.lock、src-tauri/src/lib.rs、src-tauri/src/storage_poc.rs、scripts/run-p0-007-storage-poc.ps1、README.md、YOU_AI_SOLUTION.md、PROJECT_PROGRESS.md。
关键决策：固定 rusqlite 0.40.1 的 bundled-sqlcipher-vendored-openssl 和 sqlite-vec 0.1.9；sqlite-vec 通过静态 auto-extension 注册，不加载外部 DLL；数据库事实表和 vec0 索引分离，索引允许删除后重建；固定 PoC key 只编译进测试，正式 key 必须随机生成并经 DPAPI 包装。
验证命令与结果：powershell -ExecutionPolicy Bypass -File scripts/run-p0-007-storage-poc.ps1 通过；cargo test --locked --manifest-path src-tauri/Cargo.toml 通过（3/3）；pnpm build 通过；powershell -ExecutionPolicy Bypass -File scripts/run-p0-007-storage-poc.ps1 -BuildTauri 通过，在 .tmp-p0-007/tauri-debug-target/debug/ 生成 you-ai.exe。错误 key 的 SQLCipher hmac check failed 日志是预期的负向验证。
未解决问题：正式存储仓储、DPAPI key 生命周期、备份和记忆 schema 均未实现。FTS5 unicode61 不提供中文分词，中文检索必须在阶段 3 单独设计、实现和评测。vendored OpenSSL 的 Windows debug 链接会显示缺少 ossl_static.pdb 的 LNK4099 警告，不影响成功构建或运行，但库对象不带调试符号。
建议下一任务：P0-008，验证 Windows Graphics Capture、UI Automation、DPI/多显示器坐标及密码控件过滤；不要在该任务前接入真实屏幕上传。
```

### P0-008 任务交接

```text
任务 ID：P0-008
状态：完成；双显示器实测为后续待验证项
日期：2026-07-26
目标：验证 Windows Graphics Capture 与 UI Automation 的单窗口、本地内存感知基础，不接入 Provider、上传、图像落盘或正式后台循环。
变更文件：src-tauri/Cargo.toml、src-tauri/Cargo.lock、src-tauri/src/bin/p0_008_perception_poc.rs、scripts/run-p0-008-perception-poc.ps1、README.md、YOU_AI_SOLUTION.md、PROJECT_PROGRESS.md。
关键决策：PoC 是 Cargo example，正式 Tauri 只构建 you-ai 主程序。启动即请求每显示器 DPI 感知；WGC 默认排除光标和边框，优先排除辅助窗口。当前系统不支持辅助窗口排除 API 时才回退 Default，并在结果中标记 secondary_windows_excluded=false；回退帧绝不可用于未来上传。UIA 禁止读取 Name、Value、HelpText、AutomationId；密码节点只计数后跳过。
验证命令与结果：powershell -ExecutionPolicy Bypass -File scripts/run-p0-008-perception-poc.ps1 -VerifyPasswordControl 通过；2 个纯单元测试通过。实际前台窗口抓到 2560×1528 BGRA8 内存帧，窗口 DPI 为 144，显示器物理矩形为 0,0,2560,1600。临时空 Windows 密码框抓到 542×216 内存帧，UIA 识别 1 个密码控件并报告已脱敏。pnpm build、cargo build --locked --manifest-path src-tauri/Cargo.toml --bins --features tauri/custom-protocol、pnpm tauri build --debug --no-bundle 均通过，正式产物为 .tmp-p0-008/cargo-target/debug/you-ai.exe。
后续待验证：当前机器只枚举到一块物理显示器，尚未在第二显示器或不同 DPI/负坐标场景完成真实抓帧验收；辅助窗口排除 API 在当前系统不受支持。
建议下一任务：P0-009 ADR 汇总。连接第二显示器后重跑 P0-008 验证脚本并检查每个显示器物理矩形和目标窗口帧尺寸。
```

### P0-009 任务交接

```text
任务 ID：P0-009
状态：完成
日期：2026-07-26
目标：将阶段 0 已验证的高风险决策固化为 docs/adr/ 下的架构决策记录，收尾阶段 0。
变更文件：docs/adr/README.md、docs/adr/0001-desktop-shell-tauri.md、docs/adr/0002-live2d-cubism5-pixi.md、docs/adr/0003-mimo-capability-provider.md、docs/adr/0004-local-models-whisper-bge.md、docs/adr/0005-storage-sqlcipher-sqlite-vec.md、docs/adr/0006-perception-wgc-uia.md、PROJECT_PROGRESS.md、README.md、YOU_AI_SOLUTION.md。
关键决策：ADR 只固化已有实测结论的决策，记录"为什么"，实现状态仍以本文为唯一事实源；每份 ADR 固定包含实测证据、被拒替代方案和剩余风险三节；修改已接受的 ADR 需要新实测证据并遵循冻结约束修改流程。6 项高风险依赖（桌面外壳、Live2D、MiMo Provider、本地模型、存储、屏幕感知）一一对应 ADR-0001 至 ADR-0006。
验证命令与结果：纯文档任务，未触碰代码；git status 确认仅新增 docs/adr/ 7 个文件并更新 3 份文档；人工核对 ADR 事实均来自本文已验证的 PoC 结论，无新增未验证断言。
未解决问题：双显示器实测（V-001）仍为后续验证项，已记入 ADR-0006 剩余风险；B-002 音色授权、B-005 Cubism Core 发布授权继续挂起，不阻塞开发。
建议下一任务：规划阶段 1 桌宠骨架任务清单（P1-001 起：正式聊天 UI、流式回复、Provider 配置持久化、基础数据库），经用户确认后开始实施。
```

### P1-001 任务交接

```text
任务 ID：P1-001
状态：完成
日期：2026-07-26
目标：建立正式存储骨架：SQLCipher 加密数据库、DPAPI 包装的随机密钥生命周期、版本化迁移框架和 conversations/messages schema；数据写入 LocalAppData。
变更文件：src-tauri/src/storage/mod.rs、src-tauri/src/storage/key.rs、src-tauri/src/storage/migrations.rs、src-tauri/src/storage/repository.rs、src-tauri/src/lib.rs、src-tauri/Cargo.toml、src-tauri/Cargo.lock、PROJECT_PROGRESS.md。
关键决策：256 位随机 key 用 getrandom 生成，经 CryptProtectData（含应用侧固定额外熵、CRYPTPROTECT_UI_FORBIDDEN）包装为 LocalAppData\com.youai.desktop\data\you-ai.key.dpapi；SQLCipher 使用 raw key。schema v1 建 conversations/messages，v2 增加会话内 `sequence` 并按旧 rowid 回填；消息插入、会话更新时间和结果读取处于同一事务。存储初始化失败不阻止应用启动，StorageState 保留错误并由 get_storage_status IPC 汇报。
验证命令与结果：Rust 全量测试通过；专项测试覆盖 DPAPI、加密、错误 key、迁移幂等、v1 数据升级、同毫秒消息稳定顺序和失败回滚；pnpm build 与 Tauri debug build 通过。实机数据目录已生成加密 db 和 DPAPI key，应用启动 smoke 已访问该目录并更新 WAL；迁移正确性由隔离的 v1→v2 专项测试验证。
未解决问题：DPAPI blob 与数据库的备份/恢复策略属于阶段 7；密钥轮换（rekey）未实现，当前无需求。key 文件损坏或换 Windows 用户时数据库不可解密，属预期安全行为，届时需用户决策。构建时曾因残留 you-ai.exe 进程报"拒绝访问 os error 5"，终止进程后正常，非代码问题。
建议下一任务：P1-002，Provider 配置持久化（Base URL、默认模型、能力编队落盘；Key 仍只存凭据管理器）。
```

### P1-002 任务交接

```text
任务 ID：P1-002
状态：完成
日期：2026-07-26
目标：将 Provider 非敏感配置（Base URL、聊天/代码/视觉/TTS 路由）持久化到运行时数据目录，跨重启恢复；API Key 保持只存 Windows 凭据管理器。
变更文件：src-tauri/src/settings.rs、src-tauri/src/lib.rs、src/components/SettingsWindow.tsx、src/App.css、src-tauri/Cargo.toml、src-tauri/Cargo.lock、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：配置文件为 LocalAppData\com.youai.desktop\data\settings.json；schema v2 将能力路由拆分保存，schema v1 的 `selectedModel` 自动迁移为聊天和代码路由。保存采用临时文件加重命名；文件损坏回退默认值并显示警告。非敏感配置落盘成功后才替换内存状态；成功保存清除旧警告。新 API Key 保存后若 JSON 落盘失败则恢复原凭据。API Key 字段不进入 PersistedSettings。设置页已有 Key 时自动读取模型列表，但不会生成未落盘的假默认路由；保存 IPC 保持 `settings` 参数契约；设置页切换鼠标穿透时明确作用于桌宠主窗口。
验证命令与结果：Rust 全量测试、前端构建和 Tauri debug build 通过；配置测试覆盖缺失默认、往返、覆盖保存、损坏回退、旧版迁移、未知字段和无敏感字段；ProviderState 测试覆盖落盘失败不改内存和成功后清除警告。最终复审额外修复了保存 IPC 参数不匹配和设置窗口误对自身启用鼠标穿透的问题。
未解决问题：设置窗口的人工重启恢复走查建议随 P1-004 聊天 UI 一起验收；STT 与嵌入是本地 Worker 路由，分别在阶段 2/3 接入，不写入 MiMo Provider 配置。
建议下一任务：P1-003，Chat Provider Adapter 正式化（chat.stream、取消、超时、错误归一化、reasoning_content 隔离、调用记录）。
```

### P1-003 任务交接

```text
任务 ID：P1-003
状态：完成
日期：2026-07-26
目标：将 MiMo 文本流式调用固化为可测试的 chat.stream Adapter，并持久化不含内容的调用元数据。
变更文件：src-tauri/src/provider/mod.rs、src-tauri/src/provider/sse.rs、src-tauri/src/provider/chat.rs、src-tauri/src/storage/migrations.rs、src-tauri/src/storage/repository.rs、src-tauri/src/storage/mod.rs、src-tauri/src/lib.rs、src-tauri/Cargo.toml、src-tauri/Cargo.lock、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md、docs/adr/0003-mimo-capability-provider.md。
关键决策：请求使用 api-key 请求头和异步 SSE；仅解析并输出最终 content，忽略 reasoning_content。取消使用可持续读取的 watch 状态；请求超时、网络、400/401/429/5xx、协议、无最终 content 和消费失败均归一化。仅在未产生最终内容时重试，最多三次；429 的 Retry-After 超过本地上限时直接返回，不提前重试。schema v3 的 provider_calls 仅记录 provider、capability、model、状态、延迟、token、尝试次数、HTTP 状态和失败类别；不保存 API Key、请求/回复正文或隐藏推理。
验证命令与结果：cargo test --lib --offline（32/32）；cargo test --all-targets --offline；pnpm build；pnpm tauri build --debug --no-bundle。测试使用本机 TcpListener mock，不调用 MiMo 生产 API，覆盖 SSE 分块/多行/EOF、最终 content、usage、reasoning 隔离、200 无 content、400/401/429、503 有界重试、Retry-After、超时、取消和请求体不含 API Key。调试产物已短暂启动，主进程可运行且真实 LocalAppData 数据库存在。
未解决问题：正式聊天 UI、会话回合写入和长稳验收尚未接入；真实 MiMo 请求继续留给用户从 UI 主动发起，不作为本任务验证手段。第三方 OpenSSL 静态库缺少 PDB 的链接告警为既有调试符号提示，不影响构建或测试。
建议下一任务：P1-004，聊天 UI 与流式回复（将 Adapter 接入桌宠窗口，提供取消、错误呈现和不丢失已显示内容的状态机）。
```

### P1-004 任务交接

```text
任务 ID：P1-004
状态：完成
日期：2026-07-27
目标：将正式 chat.stream Adapter 接入桌宠窗口，提供可用的流式文本聊天、取消和故障呈现。
变更文件：src/components/ChatPanel.tsx、src/App.tsx、src/App.css、src-tauri/src/lib.rs，以及为前后端流式协议调整的 Provider/存储模块。
关键决策：聊天面板维护单一活动请求；流式增量只更新同一助手气泡，避免内容跳动。取消、断网和 HTTP 错误经后端归一化后显示在对话内；已显示的流式文本不因失败被清空。私人回复不做跨会话缓存，也不显示或写入 reasoning_content。
验证命令与结果：当前回归通过 cargo test --lib --offline（38/38）、cargo test --all-targets --offline、pnpm build、pnpm tauri build --debug --no-bundle；用户从桌宠 UI 发起真实 MiMo 回合并正常收到回复。
未解决问题：当前任务只建立文字聊天体验，不包含语音播放、长期记忆、屏幕摘要或情绪控制。
建议下一任务：P1-005，接入最小 Conversation Coordinator 和完整回合落盘。
```

### P1-005 任务交接

```text
任务 ID：P1-005
状态：完成
日期：2026-07-27
目标：实现最小 Conversation Coordinator：最近会话上下文预算、完整回合原子落盘与跨重启恢复。
变更文件：src-tauri/src/conversation.rs、src-tauri/src/lib.rs、src-tauri/src/provider/chat.rs、src-tauri/src/storage/mod.rs、src-tauri/src/storage/repository.rs、src/components/ChatPanel.tsx、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：上下文仅使用最近未归档会话的已完成 user/assistant 消息，按约 3072 token 预算从最新向前纳入，再恢复为原时间顺序；不会以助手消息开头，单条超预算输入直接拒绝。仅在 Provider 成功完成后，在一个事务内创建或更新会话并成对写入 user/assistant；取消、超时和失败不留下会话或消息。若回复已显示但事务失败，UI 保留回复并明确提示本轮未保存；活动请求锁在落盘结束后才释放。
验证命令与结果：cargo test --lib --offline（38/38）；cargo test --all-targets --offline（另含 2 个 P0-008 测试）；pnpm build；pnpm tauri build --debug --no-bundle 均通过。存储专项测试覆盖完整回合的事务回滚。用户从 UI 发送真实 MiMo 消息后关闭程序，重启调试程序并人工确认会话恢复；未读取、记录或输出对话正文。
未解决问题：不实现新建/归档/切换会话 UI，不接入 Persona、长期记忆、情绪或屏幕感知上下文；这些内容仍按后续阶段逐项接入。
建议下一任务：P1-006，按聊天状态驱动 Live2D 的 thinking/speaking/idle Cue，保持渲染循环与 LLM 调用隔离。
```

### P1-006 任务交接

```text
任务 ID：P1-006
状态：完成
日期：2026-07-27
目标：把聊天请求状态映射为可见的 Live2D thinking/speaking/idle Cue，且不在渲染循环调用 LLM。
变更文件：src/App.tsx、src/components/ChatPanel.tsx、src/components/Live2DCanvas.tsx、src/live2d/aronaManifest.ts、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：ChatPanel 在发出请求后设为 thinking，在仅属于当前活动请求的首个流式 delta 到达时设为 speaking，在完成、取消或 Provider 错误后设为 idle；迟到 delta 被忽略。Live2D 只在本地 beforeModelUpdate 中读取 Cue：thinking 使用 Param7 和 ParamBodyAngleX 的侧倾/转向，speaking 使用 ParamMouthOpenY 的程序化口型与轻微点头。它们不使用情绪表情，不新增模型调用，也不修改原始模型文件。
验证命令与结果：pnpm build、pnpm tauri build --debug --no-bundle 通过。用户在真实 MiMo 流式对话中确认口型、思考侧倾/身体转向与结束后的空闲恢复均可见。初版思考姿态使用 ParamAngleX 被鼠标视线掩盖，已改用 Param7 和 ParamBodyAngleX 后复验通过。
未解决问题：原始阿洛娜资产有 17 个表情文件，但运行时 Manifest 当前仅精选 5 个。不得按文件名直接把表情等同于情绪；待阶段 5 建立可解释的情绪映射、优先级和最短保持时间后再逐项接入。
建议下一任务：P1-007，执行阶段 1 长稳与故障注入验收；不扩展功能范围。
```

### P1-007 任务交接

```text
任务 ID：P1-007
状态：完成
日期：2026-07-27
目标：完成阶段 1 的 8 小时 Live2D 长稳、Provider 故障回归，以及配置和会话的跨重启验收汇总。
变更文件：scripts/run-p1-007-soak.ps1、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：长稳监控以独立隐藏 PowerShell 进程运行，每 300 秒记录目标 you-ai.exe 的工作集、私有内存、CPU、句柄和线程数。输出在 LocalAppData\com.youai.desktop\diagnostics 下的 JSONL；不读取窗口内容、聊天文本、截图或 API Key。Provider 故障保持使用本机 mock 自动化注入，不为验收断开用户网络、篡改凭据或修改正常 Provider 设置。
验证命令与结果：cargo test --all-targets --offline 通过（38 个库测试 + 2 个 P0-008 测试）；pnpm build 通过。监控从 2026-07-27 00:42 到 08:42（本地时间）产生 97 个样本并以 completed 结束，监控期间目标进程未退出。工作集 59.64→59.76 MiB（范围 59.61–59.79 MiB）；私有内存 10.93→10.83 MiB（范围 10.82–10.93 MiB）；句柄 408→397，线程 26→22。P1-002 的设置持久化测试和 P1-005 的人工会话跨重启恢复结果纳入验收；Provider 自动化覆盖取消、超时、401、429、5xx 和有界重试。
未解决问题：该长稳结果针对当前调试构建和单一显示器；24 小时发布级长稳、安装包升级/回滚和双显示器实测仍属于阶段 7 或 V-001。语音、长期记忆、屏幕感知和情绪系统均未纳入本阶段。
建议下一任务：P2-001，先实现用户主动 PTT 采集与本地 Whisper Worker；不得在此之前接入常驻监听、音色克隆或云端音频上传。
```

### P2-001 任务交接

```text
任务 ID：P2-001
状态：完成
日期：2026-07-27
目标：实现仅由用户主动触发的 PTT 录音、本地 Whisper Worker 转写与输入框回填；不接入常驻监听、云端音频、音色克隆或 TTS 播放。
变更文件：src/audio/pttRecorder.ts、src/components/ChatPanel.tsx、src/App.css、src-tauri/Cargo.toml、src-tauri/src/local_model.rs、src-tauri/src/local_model_protocol.rs、src-tauri/src/bin/local_model_worker.rs、src-tauri/src/lib.rs、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：前端仅在“按住说”开始时请求麦克风；松开、失焦或 30 秒上限立即停止所有音轨。单声道音频仅在 WebView 与 Worker 内存中存在，重采样为 16 kHz PCM，经 stdin 二进制协议发送；不生成 WAV 或临时原始音频文件。主 UI 和 Worker 为独立进程；请求长度、并发、Worker 超时、响应长度和协议均受限。Worker 使用 P0-006 的 `large-v3-turbo` Q5_0，先检测 CUDA 与至少 1.5 GiB 空闲显存，且只有 `ggml-cuda.dll` 实际载入时才报告 CUDA；否则 CPU/8 线程。首版固定中文识别，语言和设备设置不在本任务扩展。
验证命令与结果：pnpm build、cargo check --bins --offline、cargo test --all-targets --offline、rustfmt --check（本次文件）通过。以 P0-006 的公开 11 秒 WAV 经 Worker stdin 输入验证：CUDA 实际载入 CUDA0 和 573.45 MiB 模型，完整结果约 1.11 s；强制 CPU 回退完整结果约 7.91 s；两条路径都有非空结果。错误协议输入返回结构化错误且 Worker 正常退出。2026-07-27 用户在真实桌宠窗口完成麦克风授权、按住录音和松开回填，确认中文能够正常识别。测试未创建音频输出文件，也未上传或记录任何音频正文。
未解决问题：麦克风权限拒绝路径尚未人工走查；当前按次 Worker 不是常驻模型，未验证首段流式输出；音频设备/语言选择、VAD、TTS、打断和回声抑制属于后续 P2 子项；打包时需将 Worker 作为 sidecar 纳入发行物。
建议下一任务：P2-002 音频设备与识别设置。只增加麦克风设备、识别语言和麦克风启用开关，并复用现有 PTT/Worker；不提前接入 TTS、常驻监听或云端音频。
```

### P2-002 任务交接

```text
任务 ID：P2-002
状态：已完成（用户人工验收通过）
日期：2026-07-27
目标：在设置窗口提供麦克风开关、输入设备和中文/自动识别设置，持久化后由现有 PTT 和 Whisper Worker 使用；不接入 TTS、常驻监听、云端音频或音色克隆。
变更文件：src/audio/audioSettings.ts、src/audio/pttRecorder.ts、src/components/ChatPanel.tsx、src/components/SettingsWindow.tsx、src/App.css、src-tauri/src/settings.rs、src-tauri/src/lib.rs、src-tauri/src/local_model.rs、src-tauri/src/bin/local_model_worker.rs、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：非敏感声音设置并入 schema v3 settings.json，旧配置通过 serde 默认值迁移；麦克风默认启用、默认使用系统设备、识别语言默认中文。设备枚举不会主动申请权限；首次授权前允许显示通用设备名。PTT 每次开始前通过 IPC 读取最新设置，关闭麦克风或按键已松开时不调用 getUserMedia。指定设备使用 exact deviceId，失效、拒绝权限和设备被占用均显示明确错误。识别语言由主进程从持久化设置读取并以受限 --language 参数传给 Worker，只接受 zh 或 auto。
验证命令与结果：pnpm build 通过；cargo test --all-targets --offline 通过（42 个库测试、2 个 Worker 测试、2 个 P0-008 测试）；本次 Rust 文件 rustfmt --check 和 git diff --check 通过。公开 JFK 11 秒 WAV 经内存协议送入 --language auto、CPU Worker，进程正常退出并返回非空内容。测试未保存或上传音频。
未解决问题：麦克风权限拒绝路径仍建议人工走查；Worker sidecar 打包、TTS、打断、回声抑制和常驻策略不在本任务范围。
建议下一任务：P2-003 TTS 基础播放；只做 MiMo 非流式 WAV 的内存播放、默认关闭、停止和打断，不接入流式 PCM、音色克隆或常驻监听。
```

### P2-003 任务交接

```text
任务 ID：P2-003
状态：已完成（本机 mock 自动验证与用户人工验收通过）
日期：2026-07-27
目标：为完整聊天回复接入 MiMo 非流式 WAV 合成与本地内存播放；默认关闭，用户明确开启后才调用 TTS；发送新消息、按住说话和停止朗读可立即打断。
变更文件：src-tauri/Cargo.toml、src-tauri/Cargo.lock、src-tauri/src/settings.rs、src-tauri/src/provider/chat.rs、src-tauri/src/provider/mod.rs、src-tauri/src/provider/tts.rs、src-tauri/src/lib.rs、src/audio/audioSettings.ts、src/audio/ttsPlayer.ts、src/components/ChatPanel.tsx、src/components/SettingsWindow.tsx、src/App.css、src-tauri/tauri.conf.json、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：schema v4 新增 ttsEnabled（默认 false）与固定 ttsVoice“冰糖”，兼容 v3。后端只在开关已启用时读取保存的 TTS 路由和 API Key；请求为 POST /chat/completions、api-key、mimo-v2.5-tts、assistant 文本、audio.format=wav、voice=冰糖、stream=false。响应只接受受限大小的 Base64 WAV，并校验 RIFF/WAVE；不落盘。前端仅在聊天流成功结束后以最终文本请求 TTS，以 Blob/Object URL 播放；结束、停止与卸载均 revoke。前后端均按 request/generation ID 处理取消，迟到结果不播放。调用记录只保存模型、状态、延迟、token 和失败类别，不保存文本、音频或密钥。
验证命令与结果：pnpm build、cargo test --all-targets --offline、rustfmt --check（本次 Rust 文件）和 git diff --check 通过。Rust 共 49 个库测试、2 个 Worker 测试、2 个 P0-008 示例测试通过；新增本机 mock 覆盖 WAV 请求体、choices.message.audio / choices.audio / root audio 的 Base64 形态、data URI、非 WAV 拒绝、Provider 记录与延迟响应取消。未调用真实 MiMo TTS，未写入音频文件。
未解决问题：首版没有流式 PCM、RMS/viseme 真口型、回声抑制、常驻监听或音色克隆。
建议下一任务：P2-004 真实音频能量口型；以已经播放的内存 WAV 提取低频 RMS/包络驱动 `ParamMouthOpenY`，停止后平滑回落，不增加任何 Provider 调用或麦克风采集。
```

### P2-004 任务交接

```text
任务 ID：P2-004
状态：已完成（实现、构建验证与用户人工验收通过）
日期：2026-07-27
目标：让 Live2D 口型跟随已经在本地播放的 TTS WAV 实际能量；静音段收拢，结束或打断后平滑闭合，不增加 Provider 调用或麦克风采集。
变更文件：src/audio/ttsPlayer.ts、src/components/ChatPanel.tsx、src/App.tsx、src/components/Live2DCanvas.tsx、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：TtsPlayer 用 MediaElementAudioSourceNode 将现有内存 WAV 接入 AnalyserNode，fftSize=256，读取时域样本并计算 RMS。0.018 噪声门和 6.5 增益后使用快开慢合包络，requestAnimationFrame 采样但最多约 30 Hz 向 React 输出；播放、结束、停止、失败和销毁均清理动画帧、Web Audio 节点和 AudioContext。口型值为 number | null：number 表示真实音频源接管，null 表示没有真实音频；因此 TTS 静音不会被程序化正弦口型覆盖，文字流式回复仍保留旧效果。Live2D 渲染帧再平滑一次并在低值时归零。
验证命令与结果：pnpm build 通过，TypeScript 类型检查和 Vite 生产打包成功；未新增或调用任何 Provider API，未生成音频文件。
未解决问题：当前是音量包络，不是音素级 viseme。AudioContext 不可用时保留 P2-003 播放并回退程序化口型；流式 PCM、常驻监听和音色克隆不属于本任务。
建议下一任务：P3-001，建立记忆事实与修订记录的本地加密存储基础。
```

### P3-001 任务交接

```text
任务 ID：P3-001
状态：已完成
日期：2026-07-27
目标：建立长期记忆的本地事实与修订存储，使创建、读取、纠正、软删除和审计具备严格约束与事务一致性；不接入自动抽取、检索、BGE-M3、对话注入或前端 UI。
变更文件：src-tauri/src/storage/migrations.rs、src-tauri/src/storage/memory.rs、src-tauri/src/storage/mod.rs、src-tauri/src/storage/repository.rs、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：schema v4 新增 memory_items 与追加式 memory_versions。类型限定为 episodic/semantic/procedural/relationship，敏感度限定为 normal/sensitive/restricted，状态限定为 active/superseded/deleted；内容、主题、来源 ID、变更原因、0..1 分数和有效时间均有 Rust 与数据库双层约束。纠正创建带 supersedes_id 的新事实，并把旧事实标记为 superseded、追加双方修订记录；不覆写历史。软删除从活跃查询排除并保留正文审计版本，它不是最终的彻底隐私删除。所有多记录写入处于单一事务。
验证命令与结果：rustfmt 已应用于本次 Rust 文件；cargo test --all-targets --offline 通过（55 个库测试、2 个 Worker 测试、2 个 P0-008 示例测试）；pnpm build 通过。专项覆盖 v1 到 v4 迁移与重开、创建读取、纠正不覆写、软删除过滤与审计、非法输入、未来生效记忆删除、创建/纠正/删除审计失败回滚、错误 key 拒绝读取和数据库文件无记忆明文。未调用 Provider，未写入真实用户记忆。
未解决问题：聊天尚不会自动生成或召回记忆；events、候选抽取、敏感过滤、中文 FTS、BGE-M3、vec 索引、Context Pack、管理 UI、备份与彻底隐私删除均未实现。SQLCipher vendored OpenSSL 仍有已知 LNK4099 调试符号提示，不影响构建和测试。
建议下一任务：P3-002，记忆候选与敏感过滤；只接入成功完整回合，禁止密钥、验证码、支付数据和明确私密内容写入，不提前实现检索或 UI。
```

### P3-002 任务交接

```text
任务 ID：P3-002
状态：已完成
日期：2026-07-27
目标：只在成功且已落盘的完整聊天回合后生成受控长期记忆候选；本地敏感过滤优先，拒绝项只保留无正文审计代码，候选有用户原文证据且去重后才写入。
变更文件：src-tauri/src/lib.rs、src-tauri/src/memory_candidates.rs、src-tauri/src/storage/migrations.rs、src-tauri/src/storage/memory.rs、src-tauri/src/storage/mod.rs、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：schema v5 增加 memory_items.canonical_key 和 memory_candidate_audits。成功回合先保持原有会话事务，再后台调用 memory.extract；失败不影响聊天 UI。发送给 Provider 的请求仅含系统约束和该回合用户原文，不发送助手回复、历史回合、API Key 或 reasoning_content。密码、密钥、验证码、支付信息、卡号形态、显式“不要记住”及过长原文在本地拒绝且不调用 Provider。候选仅允许 semantic/procedural/relationship，最多 2 条，要求连续原文证据、confidence >= 0.85、importance >= 0.40。接受时事实、初始修订和审计同一事务写入；拒绝审计只有会话/消息引用、决策、原因代码和提取器，不含候选正文或证据。旧 v4 数据有重复项时迁移保留全部记录，以 NULL 规范化键避免升级失败；运行时仍以 Rust 归一化键扫描去重。
验证命令与结果：本次 Rust 文件 rustfmt --check、cargo test --all-targets --offline（64 个库测试、2 个 Worker 测试、2 个 P0-008 示例测试）、pnpm build 和 git diff --check 均通过。新增本机 HTTP mock 覆盖 memory.extract 请求体、调用元数据和 token 记录，未调用真实 MiMo API。专项覆盖 v4→v5 迁移、候选接受原子提交、审计失败回滚、规范化去重、敏感拒绝审计无正文、严格证据/阈值与响应解析。
未解决问题：尚未实现 FTS/中文检索、BGE-M3、Context Pack、对话注入、记忆管理 UI、导出、彻底隐私删除或候选人工复核 UI。候选本身仍使用云模型，因此仅在通过本地敏感规则后发送用户原文；规则的误判/漏判需随离线语料评测迭代。SQLCipher vendored OpenSSL 的 LNK4099 调试符号提示仍不影响构建和测试。
建议下一任务：P3-003，先取得所需数据库迁移确认，再实现可评测的中文关键词检索基线；不自动注入对话，不接入 BGE-M3、Context Pack 或管理 UI。
```

不要粘贴大段日志或代码 diff。只记录下一位 AI 能据此继续工作的事实。
