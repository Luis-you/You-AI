# You AI 项目进度

> 角色策略：当前仅保留阿洛娜 4.6 一套 Live2D 资产和一个渲染入口。设置中的“能力连接”仅管理阿洛娜各项能力所需的服务路由，不新增角色、形象或 Live2D 模型选择。

> 本文是项目实际状态的唯一事实源，面向持续 Vibe Coding 和 AI 交接。
> 最后更新：2026-09-30（AG 框架升级第一批 AG-001~AG-006 落地 + 构建 manifest 修复，新增 ADR-0008）。
> 当前阶段：阶段 0/1/2 已完成；阶段 3（记忆）、阶段 4（屏幕理解）、阶段 7（聊天内 Agent）、阶段 8（宠物智能）均已完成代码实现并处于人工验收；阶段 5 已退役（架构替换）；阶段 6 已废弃删除；阶段 9 未开始。HiyoriAI 参考三阶段升级三项全部落地：Codex 编码委派、微信 iLink 通道、Minecraft 化身（已迭代至 MC-006）。
> 当前可运行状态：三窗口（桌宠主窗 / 详细聊天窗 / 设置窗）可运行，阿洛娜 4.6 Live2D 真实渲染；PTT + 本地 Whisper、MiMo / 本地 CosyVoice 播报、打断与真实 RMS 口型已接入。主聊天与任务由进程内 rig 0.36 Agent 引擎承担（Tauri 事件 + 命令，无 WS/子进程 runtime）；「Agent 推理」（code）路由同时服务日常对话、任务执行、记忆提炼、播报精炼、洞察判断与历史压缩；视觉、TTS、会话命名为独立路由。工具集：记忆搜索/保存、定时提醒、Tavily 搜索/提取、网页抓取、子代理委派、终端（审批 + 命令解析级硬拦截）、文件读写（审批 + 默认目录沙箱）、Skills（技能即工具）、MCP 服务器工具、`coding_agent`/`codex_projects`（Codex 委派）、`minecraft_companion`（游戏化身，27 个动作）。聊天中明确要求查看屏幕时先做一次安全单帧视觉理解再交给会话。发送前召回最多 6 条活跃长期记忆（sensitivity=normal、confidence≥0.85、importance≥0.40）注入 `[YOU_AI_MEMORY_CONTEXT]` 信封；成功回合后触发候选提炼并记录召回证据。定时任务落库自调度（DB schema v16），先认领（advance）再投递（at-most-once）。微信 iLink 与 Minecraft 化身各自复用同一 Agent 内核（会话键 `wechat-*` / `minecraft`）。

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

> 2026-08-24 经全量代码审计核对（Rust 后端 34 个源文件、前端 25 个文件、sidecar、脚本、docs）。

| 项目 | 当前事实 |
|---|---|
| Git | 分支 `main`，最新提交 `048d437 feat(integration)`；MC-002~MC-006 的 Minecraft 升级与本轮文档更新**尚未提交** |
| 远程 | `origin = http://192.168.31.234:3000/ovoc/You-AI.git` |
| 应用代码 | Tauri 2 + React 19 + TypeScript；三窗口（桌宠 main / 聊天 chat / 设置 settings，后两个由 Rust 运行时创建） |
| Rust 规模 | 34 个源文件，最大 `lib.rs` 3871 行、`agent_tools.rs` 1716 行、`provider/chat.rs` 1317 行、`storage/memory.rs` 1194 行、`codex.rs` 1139 行、`agent.rs` 1134 行 |
| 前端规模 | 25 个文件，最大 `ChatPanel.tsx` 1882 行、`SettingsWindow.tsx` 923 行、`AgentSettingsDialog.tsx` 669 行；样式集中在 `App.css`（3924 行） |
| 接口面 | 78 个 `#[tauri::command]`（全部已注册，有契约测试兜底）；后端 emit 事件 19 个 |
| 构建系统 | pnpm、Vite 7、Cargo、Tauri CLI；三个 bin（`you-ai`、`local-model-worker`、`p0_008_perception_poc`） |
| 测试基线 | 2026-09-30：`cargo test --lib` **160 passed / 0 failed / 1 ignored**（BGE 本机资产 smoke 按设计忽略）；`scripts/check-rust-discipline.ps1` 零问题；`pnpm build` 通过；`node --check` worker.js 通过 |
| 数据库 | SQLCipher + DPAPI 包装随机 key，**schema v16**，14 张表（含 FTS5 与 vec0 虚表）；`foreign_keys=ON`、WAL、`secure_delete`、`trusted_schema=OFF` |
| 设置 | `settings.json` **schema v16**（与 DB 版本同号但无关联）；四条模型路由 + 音频 + 感知 + 主动 + 权限 + 自定义指令 + Skills + MCP + Codex + 微信 + Minecraft |
| 密钥 | 路由 Key / Tavily 在 Windows 凭据管理器；微信 token 在 keyring（`you_ai_wechat_token`）；DB 主密钥为 DPAPI 包装文件；settings.json 绝不含密钥（有 `debug_assert`） |
| 默认 Live2D | 阿洛娜 4.6；13 个表情白名单（逐帧参数直写，SDK `expression()` 在本 moc3 上不持久）；原始资产另有 5 个表情对当前 moc3 无效果，不注册 |
| Agent 内核 | rig **0.36.0**（精确锁定），`max_tokens=4096`，工具轮次默认 16 / Minecraft 化身会话 32；审批超时 300s；流读看门狗 180s；历史 40 条、超 24000 字符触发后台摘要压缩 |
| 外部集成 | Codex `app-server`（RPC 30s / 崩溃退避 60s）、微信 iLink（长轮询 40s / 登录 8 分钟上限）、Minecraft sidecar（命令 30s / 连接 60s / 建造 600s / 掉线 25s 自动重连） |
| 本地模型 | Whisper `large-v3-turbo` Q5_0：CUDA 优先（显存 ≥1.5 GiB）、CPU/8 线程回退；BGE-M3 INT8 ONNX 固定 CPU、1024 维 |
| 运行时路径 | 数据库/设置在 `%LOCALAPPDATA%\com.youai.desktop\data`；诊断日志在 `%APPDATA%\com.youai.desktop\memory-extraction.log`（512 KiB 轮转）；记忆导出在 `文档\You AI Exports` |

## 已知缺陷

> 2026-08-24 全量审计发现，按影响排序。修复时在本表登记结论并移入变更记录。全部 14 项已于当日修复。

| ID | 严重度 | 位置 | 问题 | 影响 |
|---|---|---|---|---|
| D-001 | ~~高~~ ✅ 2026-08-24 | `lib.rs:151-222, 3182` | ~~TTS 槽位泄漏~~ 已修复：`begin` 改为返回 RAII 守卫 `TtsSynthesisGuard`，任意 `?` 早退/panic 展开均自动 `finish()` 释放槽位；`cancel` 取消后由持守 future 出错返回时清槽 | 回归测试 `tts_slot_is_released_when_caller_returns_early` / `tts_slot_is_released_on_panic_unwind` 覆盖 |
| D-002 | ~~中~~ ✅ 2026-08-24 | `memory_bridge.rs:198`、`agent_tools.rs:159` | ~~Rust 从不 emit `memory-updated`~~ 已修复：后台提炼写入与 `memory_save` 工具保存后均广播 `memory-updated`（携带 `created` 计数），前端长期记忆页自动刷新 | — |
| D-003 | ~~中~~ ✅ 2026-08-24 | `memory_bridge.rs:19-23, 49-54`、`agent_tools.rs:127-133` | ~~写入/召回阈值不一致~~ 已修复：召回门槛提为 `pub(crate)` 常量，提炼写入前用 `meets_recall_threshold` 同标准筛除并留 `below_recall_threshold` 审计；提炼 prompt 显式声明两个门槛；`memory_save` 的 importance 下限对齐召回门槛 | 回归测试 `write_threshold_matches_recall_threshold` / `extraction_prompt_declares_thresholds` 覆盖 |
| D-004 | ~~中~~ ✅ 2026-08-24 | `agentClient.ts:62-70` | ~~`tool-event` 一律映射为 `tool.complete`~~ 已修复：按 `status` 分流为 `tool.start`/`tool.complete`/`tool.failed`；`ChatPanel` 计数按 toolCallId 去重累加，工具卡逐工具显示「进行中/未完成」 | — |
| D-005 | ~~中~~ ✅ 2026-08-24 | `agent.rs:750-757, 805-806` | ~~主对话 token 用量恒 None~~ 已修复：从 rig `FinalResponse.usage()` 回填 `prompt_tokens`/`completion_tokens`（聚合本轮多回合）；本地 TTS 无 token 概念保持 None | 用量面板不再漏掉主对话来源 |
| D-006 | ~~中~~ ✅ 2026-08-24 | `tauri.conf.json:29` | ~~CSP `img-src` 不含 `data:`~~ 已修复：`img-src 'self' data: asset: http://asset.localhost`，仅放行 `data:` 图片来源（微信登录二维码所需），未放宽其他指令 | 生产构建下二维码可显示 |
| D-007 | ~~中~~ ✅ 2026-08-24 | `lib.rs:1662-1670`、`cronClient.ts:73-82` | ~~`task` 硬编码 `false`~~ 已修复：`NewCronJobInput` 增加 `task` 字段由调用方显式指定；前端 `createCronJob` 默认 `task: false`（提醒型），设置页可勾选执行型 | — |
| D-008 | ~~中~~ ✅ 2026-08-24 | `embeddings.rs:143-176`、`local_model.rs:195-219` | ~~依赖 `.tmp-p0-006` 开发目录~~ 已修复：模型资产（bge-m3/python-deps/whisper/whisper-cuda，约 2.3GB）迁入数据目录 `models/`；两个解析器统一为「程序目录 models → 数据目录 models」，删除祖先目录回退；bench 脚本默认路径同步改为数据目录；`.tmp-p0-006` 已删 | 端到端验证：BGE-M3 worker 从新路径返回 1024 维单位向量（被 ignore 的 e2e 测试手动跑通） |
| D-009 | ~~低~~ ✅ 2026-08-24 | `agent_tools.rs:532-618` | ~~词法沙箱可经目录链接绕出~~ 已修复：在词法 `..` 归一化之上增加真实路径层——对存在的最深祖先 `canonicalize`（解析 junction/symlink/8.3 短名）再做前缀比较 | 回归测试用真实 symlink/junction 验证越界被拦截、目录内正常路径放行 |
| D-010 | ~~低~~ ✅ 2026-08-24 | 前端多处 | ~~死代码与过时文案~~ 已修复：diff 卡片链路（`ChatDiffViewer.tsx`+`react-diff-view`）整体移除；`connectionIssue` 死状态改造为 `systemNotice` 提示条并接入 `agent-error` 流前错误文案；「模型编队」过时文案更正为「模型与服务」 | 维护误导问题已消除 |
| D-011 | ~~低~~ ✅ 2026-08-24 | `Cargo.toml:41` + `Cargo.lock` | ~~伞 crate 拉入双 rig-core~~ 已修复：改为直依 `rig-core = "=0.36.0"`（其 lib 名即 `rig`，代码零改动）；Cargo.lock 由 8474 行减至 2451 行（-6020），伞 crate 的 5 个可选子 crate 及其 0.38 依赖树整体移除。注：审计所称「同编译单元两个 rig-core」实为 lockfile 记录噪音（可选依赖未激活不参与编译），但仍值得清理 | — |
| D-012 | ~~低~~ ✅ 2026-08-24 | 仓库根 | ~~残留临时产物~~ 已清理：`.tmp-arona-render*.png`、`.tmp-live2d*.png`、`.tmp-core/`、`.tmp-p0-007/`、`.tmp-p0-008/`、`scripts/__pycache__/`（含误入 git 的 `.pyc`）已删；`p0_008_perception_poc` bin 与其运行脚本已移除。**保留** `.tmp-p0-006/`：D-008 修复前它是本机 BGE-M3 模型唯一来源 | 仓库整洁度恢复；`.gitignore` 已补 `__pycache__/`/`*.pyc` |
| D-013 | ~~低~~ ✅ 2026-08-24 | `lib.rs:1972` | ~~`save_model_route` 不广播事件~~ 已修复：保存路由后 emit 事件，其他窗口视图自动刷新；用户可见错误文案中的机器专属绝对路径已清除（全仓 `F:\` 扫描为零） | — |
| D-014 | ~~低~~ ✅ 2026-08-24 | `lib.rs` 契约测试 | ~~相对路径读源码~~ 已修复：改用 `env!("CARGO_MANIFEST_DIR")` 拼绝对路径，workspace 根跑 `cargo test` 不再 panic | — |

## 已完成

### 项目与文档

- [x] 在 `F:\you_ai` 初始化 Git 仓库，默认分支为 `main`。
- [x] 配置内网远程 `origin`。
- [x] 完成 AI 桌宠总体技术方案。
- [x] 完成 N.E.K.O 参考项目专项评审。
- [x] 建立 README、技术方案和 AI 进度交接文档分层。
- [x] 将私有模型、参考仓库、密钥、运行数据和构建输出加入 `.gitignore`。

### Provider 能力路由

- [x] schema v4 单 Provider 自动迁移到 schema v5 的聊天、记忆、代码、视觉和 TTS 五条独立路由。
- [x] 每条路由独立配置 Base URL、Bearer / `api-key` / 无鉴权、API Key 和模型 ID；自定义 HTTPS 以及本机/局域网 HTTP 地址可用。
- [x] `GET /models` 使用卡片当前尚未保存的连接信息，不过滤 Provider 返回的模型；55 个模型可完整返回、搜索、滚动和点击选择，也可手动填写。
- [x] URL 或鉴权方式变化时强制输入新 Key，禁止把旧 Provider 凭据发送给新连接；状态提示独占卡片一行，不挤压操作按钮。

### 阶段 1 桌宠骨架

- [x] P1-004：聊天面板接入 MiMo 流式回复，支持取消、错误呈现和已显示文本保留。
- [x] P1-005：最近完整会话可跨重启恢复；上下文预算和完整回合原子落盘已接入。
- [x] P1-006：聊天状态本地驱动 Live2D 的思考、说话和空闲 Cue，并完成真实流式对话人工验收。

### 会话体验改进

- [x] UX-001：主面板只保留脚下快捷输入、麦克风、发送以及独立的“聊天 / 新建”按钮；取消回复气泡，助手文字回复统一在详细聊天窗口查看，主窗口可使用 TTS 播报。
- [x] UX-001：新增独立详细聊天窗口，包含最近 50 个会话的列表、新建、切换和二次确认的永久删除，以及完整历史消息、PTT、TTS 与停止朗读。
- [x] UX-001：当前选择在两个窗口同步；流式回复期间禁止切换或新建；空白新会话仅在第一轮成功回复后创建并持久化；长期记忆不按会话隔离。

### 阶段 2 语音闭环

- [x] P2-001：PTT 与本地 Whisper Worker。
- [x] P2-002：麦克风设备、识别语言与开关。
- [x] P2-003：MiMo WAV 内存播放与打断。
- [x] P2-004：真实音频 RMS 口型，用户人工验收通过。

### 阶段 3 记忆 v1

- [x] P3-001：SQLCipher 事实/修订 schema、创建读取、纠正、软删除、审计与事务测试。
- [x] P3-002：成功回合的受控候选抽取、本地敏感过滤、原文证据校验、规范化去重和无正文审计。
- [x] P3-003：SQLCipher 内的 FTS5 中文双字词/ASCII 关键词检索基线。
- [x] P3-004：BGE-M3 INT8 ONNX CPU Worker、schema v7 vec0 索引、可重建维护与向量检索 API。
- [x] P3-005：受控 Context Pack、关键词/向量有限融合、冲突去重与聊天 system 注入。
- [x] P3-006：设置窗口内的记忆查看、搜索、纠正、JSON 导出、语义索引重建与彻底删除。

### 阶段 4 屏幕理解

- [x] P4-001：`settings.json` schema v6 保存“关闭 / 按需”和首次选择完成状态；默认关闭，首次启动引导与设置页已接入。该任务不读取屏幕、不调用视觉模型、不上传内容。
- [x] P4-002：Rust 进程内状态机和主窗口“观察 / 停止观察”入口已接入并通过桌面验收；关闭模式拒绝启动，切换为关闭或重启自动复位。
- [x] P4-003：正式单窗口内存单帧捕获与 UIA 脱敏摘要已接入并通过桌面验收。原始帧不落盘，密码节点先跳过，UIA 不读取正文属性，不调用视觉 Provider；不可转换为 Graphics Capture 目标的系统窗口会自动跳过。
- [x] P4-004：本地敏感场景分类、进程级黑名单、密码区域内存遮罩与结构化上传阻断已实现并通过桌面验收；浏览器 UIA 节点拒绝访问时安全降级为禁止上传，不再中断抓帧。
- [x] P4-005：独立视觉路由的 OpenAI 兼容单帧理解、结果隔离、停止取消和仅元数据调用记录已实现并通过自动回归与真实 Provider 桌面验收；安全窗口理解成功、在途取消成功，已校验前台 PID 的 Edge 窗口仍被本地阻断。
- [x] P4-006：低频辅助模式已实现并通过自动与桌面验收；首次采样仅建立本地基线，前台窗口变化或 64 位感知指纹汉明距离至少 8 才视为明显变化，无明显变化不请求视觉模型。后台最多每 30 秒采样一次，视觉请求最短间隔 60 秒、每小时不超过 10 次；关闭或切换模式会取消在途请求并使旧采样失效。
- [x] P4-007：阶段验收已完成。敏感应用、无法可靠过滤的浏览器和密码遮罩不完整场景均保持本地上传阻断；视觉固定系统提示与实际 OpenAI 兼容请求体测试均要求把图像视为不可信数据，禁止执行图中指令、批准工具调用或修改角色、记忆、权限和安全策略。原图与感知指纹不落盘、不进入聊天、记忆或工具链；P4-008 后只有显式屏幕问题的受控文本摘要会进入对应 Hermes 会话。单显示器密码控件 PoC 通过；真实双屏、负坐标、混合 DPI 和更多第三方密码控件待对应设备验证。
- [x] P4-008：显式屏幕问题已接入 Hermes 对话。聊天中明确要求查看屏幕、窗口、界面、页面或当前报错时自动执行一次安全观察；成功后将最多 2000 字的视觉摘要包装为 `YOU_AI_SCREEN_CONTEXT`，失败或本地阻断则显示真实原因且不提交无视觉上下文的 Agent 请求。原图仍不落盘；摘要只进入对应 Hermes 会话，不进入长期记忆，历史 UI 只显示用户原话。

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
- [x] ADR-0006：Windows Graphics Capture + UIA 只读脱敏摘要、跨 Windows 版本的 target-only 捕获语义与上传边界（P0-008/P4-005）。
- [x] 每份 ADR 均包含实测证据、被拒替代方案和剩余风险；阶段 0 退出条件（所有高风险依赖有实测结论或替代方案）已满足。

## 正在进行

**Minecraft 化身实测（当前焦点）**：MC-002~MC-006 六批升级已完成代码与自动验证，等游戏内实测反馈。测试须在 **≤1.21.x** 的世界（mineflayer 最高支持 1.21.11，用户游戏版本 26.1.2 需切版本）。异常排查取 `%APPDATA%\com.youai.desktop\memory-extraction.log` 的 `[minecraft]`/`[tool]`/`[panic]` 行。

**阶段 8「宠物智能」桌面验收**：P8-001~P8-004 代码完成、P8-005 自动回归通过；待做 24h 打扰度与视觉调用成本实测、真实恶意画面注入对抗、主动观察卡片→「去聊天」注入链路、表情标记驱动验证。

**阶段 7 / 阶段 3 / 阶段 4 端到端验收**：真实任务、审批、失败、YOLO、取消路径与跨会话记忆召回/纠正/彻底删除仍未完成人工验收。

2026-08-22 完成全项目多轮审查（5 视角 + 2 路交叉验证，报告见 `docs/review-2026-08-22.md`）并修复其 Top 8 与大部分 Medium 项：技能/内置工具重名审批绕过（H1）、同会话单飞 TOCTOU（H2）、记忆召回阻塞 tokio 执行器（H3）、终端子串黑名单可绕过（H4，改命令解析级拦截）、审批卡盲批（H5，携带截断参数）、流式无看门狗（H6，180s 读超时自动收尾）、摘要压缩覆写新上下文（H7，历史版本号比对）、前端切会话 isStreaming 卡死与观察摘要跨会话泄漏（H8/M2）。另修复 cron 先认领再投递（M3）、事件订阅失败自愈（M4）、诊断日志轮转（M5）、文件工具默认目录沙箱（M6）、AgentEngine 死代码收敛（M7）、轮询 in-flight 守卫（M9）、记忆信封注入面收敛（M10）、双屏幕信封嵌套（M12）、MCP 首连竞态（M13）、Tavily Key 迁入凭据管理器（M1）。审查报告中的「删除会话 FK」为误报，不需修。

2026-08-24 完成全量代码审计（Rust 后端 + 前端 + sidecar + 脚本 + docs 逐文件），产出「已知缺陷」表 D-001~D-014 并据此修订三份文档；缺陷本身尚未修复。

2026-08-24 完成 CLEAN-001（D-010/D-012）：① 移除 diff 卡片链路——`ChatDiffViewer.tsx` 删除、`react-diff-view` 依赖与 diff 卡片样式清除；② `connectionIssue` 死状态（只会被置 null）改造为 `systemNotice` 系统提示条，接入 Rust `agent-error` 的流前错误文案（MCP 连接失败、工具重名等此前被静默丢弃），idle 时自动清除、可手动关闭；③ 「模型编队」更正为「模型与服务」；④ 删除 `p0_008_perception_poc` bin、`run-p0-008-perception-poc.ps1`、误入 git 的 `.pyc` 与全部 `.tmp-*` 渲染/基准产物（`.tmp-p0-006/` 因承载 BGE-M3 模型、D-008 未修复而保留）；⑤ `.gitignore` 补 `__pycache__/`/`*.pyc`；⑥ `package.json` 新增 `check`/`check:rust`/`verify` 一键校验脚本。验证：`tsc --noEmit` 通过、`check-rust-discipline` OK、`cargo test --lib` 145 通过、`node --check worker.js` 通过。

2026-08-24 复核确认 FIX-001/FIX-002/FIX-003 代码已落地（前一工作会话实现，本会话验收）：① D-001 `TtsSynthesisState::begin` 返回 RAII 守卫 `TtsSynthesisGuard`，早退/panic 展开均自动释放单飞槽位，回归测试覆盖「早退后可再次合成」与「panic 展开释放」；② D-002 `memory_bridge.rs:198` 提炼写入后、`agent_tools.rs:159` `memory_save` 后均 emit `memory-updated`；③ D-004 `agentClient.ts` 按 `status` 分流 `tool.start/tool.complete/tool.failed`，`ChatPanel` 按 toolCallId 去重累加并逐工具显示进行中/未完成；④ D-006 `tauri.conf.json` CSP `img-src` 补 `data:`。验证：`tsc --noEmit` 通过、`check-rust-discipline` OK、`cargo test --lib` 145 通过（含 6 项 TTS 专项）、`node --check worker.js` 通过。

2026-08-24 全量 review 一轮（五轴：正确性/可读性/架构/安全/性能），追认登记前序会话已落地的六项修复：D-003（写入/召回阈值统一 `meets_recall_threshold` + prompt 声明门槛 + 审计）、D-005（主对话 `FinalResponse.usage()` 回填 token 用量）、D-007（`cron_create_job` 放开 `task` 字段，前端默认提醒型）、D-009（路径沙箱增加 canonicalize 真实路径层，拦截 junction/symlink/短名绕过，含 symlink 回归测试）、D-013（`save_model_route` 保存后广播事件、错误文案绝对路径清零）、D-014（契约测试改用 `CARGO_MANIFEST_DIR`）。红旗扫描（unwrap/panic/硬编码路径/密钥/eval）无新增问题；`expect("... lock")` 为项目既有 mutex 中毒约定。**遗留**：D-008（`.tmp-p0-006` 开发期模型目录依赖，打包分发前必须解决）、D-011（Cargo.lock 双 rig-core 版本）。MC-007/P8-005/ACC-001 为真实环境人工验收项，无法自动化完成。

2026-08-24 修复最后两项遗留缺陷并二轮 review：① D-008——模型资产迁入数据目录 `models/`（robocopy 后因 Windows 长路径静默丢失 numpy/onnxruntime 两个包，用 `pip install --target` 补齐，BGE-M3 e2e 测试跑通）；`embeddings.rs`/`local_model.rs` 解析器统一为「程序目录 models → 数据目录 models」两候选，删除 `.tmp-p0-006` 祖先回退；bench 脚本默认路径同步；`.tmp-p0-006` 删除。② D-011——直依 `rig-core "=0.36.0"` 替代伞 crate（其 lib 名即 `rig`，代码零改动），Cargo.lock 减 6020 行。验证：`cargo test --lib` 145 通过 + BGE-M3 e2e 1 通过、`tsc --noEmit` 通过、`check-rust-discipline` OK、`node --check worker.js` 通过、编译警告回到基线 4 条。至此 D-001~D-014 全部清零，仅剩三项人工验收（MC-007/P8-005/ACC-001）。

## 下一任务

严格按优先级推进。一次默认只执行一个任务。

| ID | 优先级 | 任务 | 完成条件 |
|---|---|---|---|
| ~~FIX-001~~ | ~~P0~~ | ✅ 2026-08-24 完成：D-001 TTS 槽位改 RAII 守卫，含早退/panic 回归测试 | `cargo test --lib tts_` 6 项全过 |
| MC-007 | P0 | Minecraft 游戏内实测收尾 | 跟随/采集/合成/熔炼/战斗/建造/生存动作在 ≤1.21.x 世界逐项验证；失败必在游戏内出声；异常有日志定位 |
| ~~FIX-002~~ | ~~P1~~ | ✅ 2026-08-24 完成：D-002 提炼/保存后 emit `memory-updated`；D-004 `tool-event` 按 status 分流 + 计数去重累加 | 见缺陷表登记 |
| ~~FIX-003~~ | ~~P1~~ | ✅ 2026-08-24 完成：D-006 CSP `img-src` 补 `data:` | 生产构建二维码可显示（待发布构建复核） |
| P8-005 | P0 | 阶段 8 验收 | 24h 打扰度与成本实测、恶意画面注入对抗、敏感场景阻断回归 |
| ACC-001 | P0 | 阶段 3/4/7 桌面验收 | 真实任务、审批、YOLO、取消、跨会话记忆召回/纠正/彻底删除 |
| ~~CLEAN-001~~ | ~~P2~~ | ✅ 2026-08-24 完成：D-010 死代码与过时文案、D-012 临时产物均已清理 | 见缺陷表登记与变更记录 |

推荐下一步：MC-007 游戏内实测收尾；ACC-001 桌面验收。二者均需真实环境人工操作。

### 历史任务表（仅作记录）

> 下表 P7-004~P7-007 描述的是已移除的 Hermes 托管路径；自研 rig 内核已于 2026-08-05 全面接管（含 Skills/MCP/长期记忆/会话命名）。

| ID | 优先级 | 任务 | 交付物 | 完成条件 |
|---|---|---|---|---|
| P6-001 至 P7-003b | — | 旧自制 Agent 路径 | Worker、JSON/tool-calling 循环、独立代码页 | 已废弃并于 2026-07-30 删除 |
| P7-004 | P0 | Hermes Agent Desktop 主链路（历史） | 托管 runtime、Gateway、会话历史、工具/审批/Skills/MCP/Cron 与恢复 | 已被自研 rig 内核取代（2026-08-05）；验收项按新内核执行 |
| P7-005 | P0 | 阿洛娜人格统一 | CSP 人格包、preamble 固定注入、表情标记联动 | rig 内核 preamble 注入 SOUL_PERSONA + SOUL_RULES；表情改模型标记驱动（P8-003）；待闲聊/任务/审批/失败路径桌面验收 |
| P7-006 | P0 | 长期记忆桥接 | Session 前受控 Context Pack、完成回合候选提炼、证据与删除语义 | rig 内核已实现（发送前召回 + 回合后提炼 + memory_search/save 工具）；跨会话召回/纠正/彻底删除待桌面验收 |
| P7-007 | P1 | MCP 记忆服务（历史） | `you-ai-memory-mcp` stdio MCP server | 已随 Hermes 移除；agent 主动记忆由内置 memory_search/memory_save 工具承担（免审批、带审计） |

### 阶段 8 任务清单（宠物智能，2026-08-01 用户确认立项）

目标：把已铺设的感知、记忆、情绪管线接到行为上，让阿洛娜从「通用助手」变成「会主动关心老师的桌宠」。原阶段 8「巩固与发布」顺延为阶段 9，内容不变。

| ID | 优先级 | 任务 | 交付物 | 完成条件 |
|---|---|---|---|---|
| P8-001 | P0 | 主动观察交流 | 辅助摘要→本地决策门（前台应用类别/持续时间/时间段启发式过滤）→LLM 开口判断→治理门→小提醒卡片 | 复用 P4-006 限频（视觉每小时≤10 次）与 P5-007 治理（安静时段/频率上限/8h 冷却/不抢焦点）；本地启发式过滤后只有少数候选进入 LLM 判断；第一版只走小提醒卡片，不语音播报、不自动展开聊天窗 |
| P8-002 | P0 | 观察上下文进对话 | 点「去聊天」时把触发摘要注入该轮 Hermes 会话（`YOU_AI_SCREEN_CONTEXT` 信封），语音播报过滤技术内容 | **2026-08-22 代码完成**：摘要经 Rust 一次性槽位（`take_pending_observation_context`）移交详细聊天窗，`source=you_ai_proactive_observation` 信封注入下一轮；信封规则保留不可信数据/禁止入记忆；历史只显示用户原话；待桌面实测 |
| P8-003 | P1 | 情绪进上下文 | 当前情绪状态作为受控文本注入 prompt，影响语气 | **2026-08-22 代码完成（适配实现）**：PAD/关系状态系统已随模型标记驱动表情移除；改为前端解析 `[YOU_AI_EXPRESSION]` 白名单枚举后经 `report_avatar_expression` 上报，preamble 注入 `[YOU_AI_EMOTION_STATE]`（仅白名单值、缺失不注入、非白名单/夹带文本丢弃有单测）；待桌面实测 |
| P8-004 | P1 | 观察入口收编 | 移除桌宠窗口「观察 / 停止观察」按钮；按需观察统一收归聊天入口 | **2026-08-22 代码完成**：桌宠按钮与配套状态/监听已移除；设置页保留模式管理并新增感知运行状态行（原按钮的辅助状态显示迁移至此）；聊天内按需观察链路不变；待桌面实测 |
| P8-005 | P0 | 阶段验收 | 打扰度、成本、注入对抗与隐私阻断回归报告 | **自动回归已完成**（Rust 116 passed / 1 ignored 含 P8 新增 4 项、纪律检查零问题、pnpm build 通过；洞察清洗/一次性槽位/表情白名单注入对抗均有覆盖）；**待执行**：24h 打扰度与视觉调用成本实测、真实恶意画面注入对抗、桌面人工验收 |


### 阶段 4 任务清单（屏幕理解）

| ID | 优先级 | 任务 | 交付物 | 完成条件 |
|---|---|---|---|---|
| P4-001 | P0 | 感知模式设置与首次引导 | schema v6、关闭/按需设置页、首次选择 | 已完成并由用户验收：默认关闭；跳过路径等同关闭；选择与跨重启保持正常 |
| P4-002 | P0 | 按需观察触发与本地状态机 | 主动触发入口、状态显示、取消与错误恢复 | 已完成并通过桌面验收 |
| P4-003 | P0 | 正式单窗口捕获与 UIA 脱敏摘要 | 内存单帧、窗口几何、非正文结构摘要 | 已完成并通过桌面验收；原始帧不落盘，密码节点跳过；23H2 的 target-only 默认捕获等价于辅助窗口排除 |
| P4-004 | P0 | 敏感场景、黑名单与遮罩 | 本地阻断策略、应用黑名单、敏感区域遮罩 | 已完成并通过桌面验收；浏览器 UIA 失败会安全降级且禁止上传 |
| P4-005 | P0 | 视觉 Provider 单帧理解 | 视觉路由执行、结果隔离、取消与调用元数据 | 已完成真实 Provider 桌面验收；安全窗口理解和在途取消成功，已校验前台 PID 的浏览器仍禁止上传 |
| P4-006 | P1 | 差异检测与低频辅助模式 | 本地变化检测、低频采样与速率限制 | 已完成：30 秒本地采样，首帧建基线；窗口变化或指纹距离至少 8 才请求，最短间隔 60 秒、每小时最多 10 次；可随时关闭且不持续上传视频 |
| P4-007 | P0 | 阶段验收 | 隐私、安全、DPI、多显示器和故障回归报告 | 已完成：单显示器密码控件 PoC 与安全回归通过；真实双屏、负坐标、混合 DPI 和更多第三方密码控件待设备验证 |
| P4-008 | P0 | 视觉对话闭环 | 显式意图触发、Hermes 摘要信封、历史还原和失败提示 | 代码与自动验证完成；待桌面实测真实视觉 Provider、隐私阻断、取消和历史重载 |

### 阶段 5 任务清单（情绪与主动性）

| ID | 优先级 | 任务 | 交付物 | 完成条件 |
|---|---|---|---|---|
| P5-001 | P0 | PAD 情绪状态核心 | 进程内状态、受限事件输入、时间衰减与可重复单元测试 | 已完成：每轴单次变化最多 0.12、15 分钟半衰期、同序列可重复；不持久化、不接入 LLM 或表情文件 |
| P5-002 | P0 | 情绪到 Avatar Cue 的受控映射 | 表情语义映射、优先级、最短保持与回退测试 | 已完成：PAD→neutral/blush/starEyes/gloomy/angry 经优先级与 4 秒最短保持端到端驱动 Live2D；无表情或冲突回退 neutral，避免抖动 |
| P5-003 | P0 | 受控情绪事件输入 | 结构化错误结果到 PAD、可恢复错误白名单、显式时间衰减与回归测试 | 已完成：可恢复 Provider 故障产生固定小幅变化；用户/LLM/视觉原文、普通聊天成功、取消和不可恢复错误均不产生事件 |
| P5-004 | P0 | 普通聊天中性策略 | 移除“聊天成功＝害羞”的映射 | 已完成：普通聊天成功不产生 PAD 事件；脸红等角色化表情由后续受控语义评估负责 |
| P5-005 | P0 | 受控语义情绪评估 | 独立路由、固定 JSON 枚举、本地 PAD 映射与隐私边界 | 已完成：独立路由默认关闭；只发送阿洛娜已生成回复；严格解析六值枚举，异常等同 `none`，不持久化评估正文 |
| P5-006 | P0 | 独立关系状态 | schema v10 单行状态、六值受控来源、衰减、查看与二次确认清除 | 已完成：信任/熟悉感/疲劳/好奇限制在 `[0,1]`；只消费本地已解析枚举；不保存原文、截图或模型输出，不进入长期记忆；清除恢复基线 |
| P5-007 | P0 | 主动交流治理 | 本地 gate、安静时段、频率上限、可撤销提示与回归测试 | 代码与自动回归通过：不调用 LLM、不读取屏幕/聊天；默认关闭；“稍后 / 去聊天”均进入 8 小时冷却；桌面人工验收待执行 |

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
| P3-001 | P0 | 记忆存储基础 | schema v4 的事实/修订表与事务仓储 | 历史迁移与当前管理所需读取/纠正/彻底删除契约保留；旧聊天写入、软删除和仅测试可达 API 已清理 |
| P3-002 | P0 | 记忆候选与敏感过滤 | 结构化候选、规则过滤和写入边界 | 旧 SSE 实现已删除；P7-006 已面向 Hermes 重新实现成功回合候选提炼与审计 |
| P3-003 | P0 | 中文关键词检索基线 | 可评测的中文查询扩展/分词与 FTS 索引 | FTS schema、回填与派生索引维护保留，P7-006 已将其接入发送前召回 |
| P3-004 | P0 | BGE-M3 与向量索引 | 本地嵌入 Worker、vec0 索引和存储层向量检索 | BGE Worker、pending/stale、纠正/删除清理和重建保留，P7-006 已接入向量召回 |
| P3-005 | P0 | 记忆上下文与冲突处理 | 有引用和 token 预算的 Context Pack | 旧 SSE Context Pack 已删除；P7-006 已实现 Hermes 专用 `[YOU_AI_MEMORY_CONTEXT]` 信封 |
| P3-006 | P1 | 记忆管理与彻底删除 | 查看、纠正、导出、删除和索引重建 UI | 已完成：schema v8、设置窗口管理页、纠正历史、JSON 导出、BGE-M3 索引重建及事务级整链彻底删除；正文和派生索引零残留测试通过 |
| P3-007 | P1 | 阶段 3 验收 | 跨重启召回、纠错、删除和重建报告 | 旧链路验收历史保留；Hermes 下的跨会话召回、自动写入、纠正与彻底删除统一在 P7-006 端到端验收 |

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
- 设置入口提供自动模型列表和按实际消费者划分的四条模型路由：Agent 推理（code）、视觉、TTS、会话命名（session_title）。Agent 推理同时服务日常对话、任务执行和长期记忆候选提炼；旧聊天/记忆/情绪评估字段只在读取旧设置时忽略，不再进入内存结构或保存结果。API Key（含 Tavily）保存于 Windows 凭据管理器；本项目不设置月度费用硬上限，费用由用户自有渠道管理。

## 阶段状态

| 阶段 | 状态 | 说明 |
|---|---|---|
| 0 风险 PoC | 已完成 | P0-001 至 P0-009 全部完成；决策固化于 `docs/adr/`；双显示器实测为后续验证项 |
| 1 桌宠骨架 | 已完成 | P1-001 至 P1-007 已完成；8 小时 Live2D 长稳与 Provider 故障回归通过 |
| 2 语音闭环 | 已完成 | P2-001 至 P2-004 均已完成并通过人工验收 |
| 3 记忆 v1 | 代码完成，人工验收中 | rig 内核已实现发送前召回、成功回合候选提炼、证据记录与 memory_search/save 工具；跨会话召回、纠正及彻底删除待桌面验收 |
| 4 屏幕理解 | 代码完成，人工验收中 | P4-001 至 P4-008 已实现；视觉对话、双屏、负坐标、混合 DPI 与更多第三方密码控件仍有人工验收项 |
| 5 情绪与主动性 | 已退役（架构替换） | PAD 情绪系统与独立关系状态已随「模型标记驱动表情」移除（2026-08 内核切换）；表情由 `[YOU_AI_EXPRESSION]` 白名单枚举驱动，主动交流治理由 P8-001 观察链路继承 |
| 6 受限工具基础 | 已废弃并删除 | P6-001 至 P6-005 已由 Hermes 取代；旧 Worker、命令、策略和独立面板已删除 |
| 7 聊天内 Agent | 代码完成，人工验收中 | 自研 rig 内核（2026-08-05 取代 Hermes）：会话/流式/工具循环/审批/Skills/MCP/会话命名均已实现；待真实任务、审批、失败、YOLO、取消及跨会话记忆验收 |
| 8 宠物智能 | 代码完成，验收中 | P8-001 至 P8-004 均已实现（2026-08-22）；P8-005 自动回归通过，24h 打扰度实测待执行 |
| 9 巩固与发布 | 未开始 | 原阶段 8，2026-08-01 顺延；依赖前述阶段完成 |
| 外部集成（HiyoriAI 三阶段） | 代码完成，Minecraft 实测中 | Codex 编码委派、微信 iLink 通道均已落地并通过自动回归；Minecraft 化身已迭代至 MC-006（27 个动作，含建造/生存），游戏内实测进行中 |

## 已冻结约束

以下决策在出现实测证据前不应随意修改：

- Tauri 2 + Rust 模块化单体。
- 主窗口透明、无边框、始终置顶，位置/尺寸由官方窗口状态插件恢复；鼠标穿透默认关闭且不跨重启持久化，`Ctrl+Shift+Y` 作为恢复热键。
- React + TypeScript 前端。
- SQLite/SQLCipher 单一事实源；固定 `rusqlite 0.40.1` 的 SQLCipher vendored OpenSSL 构建与 `sqlite-vec 0.1.9` 静态自动扩展。WAL、版本化迁移和 vec0 索引重建已验证；FTS5 `unicode61` 不提供中文分词，阶段 3 必须单独处理。
- 本地模型使用隔离 Worker；工具执行由进程内 rig Agent 内核负责（2026-08-05 起），不保留自制 Tool Worker，也不再依赖 Hermes Runtime。
- 本地模型基线：P2-001 的 PTT 以独立 `local-model-worker.exe` 处理：主进程向 stdin 发送受长度限制的 16 kHz PCM 二进制协议，Worker 直接调用 Whisper DLL，原始音频不落盘。CUDA 后端必须同时满足可用显存至少 1.5 GiB 和 `ggml-cuda.dll` 实际加载；否则返回 CPU/8 线程结果。Worker 协议错误或超时不退出 UI。P2-002 允许从设置中选择系统默认/指定麦克风及中文/自动识别；常驻策略与 BGE-M3 并发调度留待后续子项。
- Provider 按能力路由，不在领域层写死 MiMo SDK 或单一“默认大模型”；聊天/代码、视觉、TTS、STT、嵌入必须分别声明 Provider、模型和验证状态。系统托盘和标题栏均打开同一独立设置窗口，当前 Base URL/默认模型与鼠标穿透可在此管理，API Key 仅存 Windows 凭据管理器。
- 本项目不设置 MiMo 月度费用硬上限，费用由用户自有渠道管理；正式 Provider Adapter 仍须记录 token、延迟、失败类别，并在未来收到 429 时尊重 `Retry-After`。
- 默认屏幕感知关闭，首次启动引导选择。
- P0-008 使用 Windows Graphics Capture + UI Automation；PoC 启动时启用每显示器 DPI 感知，且只在内存中保留单帧统计。P4-005 已修正 PoC 对 23H2 回退的保守误判：`IncludeSecondaryWindows` 在 24H2 才引入且默认 false，旧版 target-only 默认捕获可按辅助窗口已排除处理。
- 音色克隆关闭。
- 聊天内 Agent 首发 L3；高风险操作仍不可用。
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
| B-006 | Whisper/BGE-M3 最终量化规格未知 | 已解决 | P0-006 已冻结 Whisper CUDA 优先/CPU 回退和 BGE-M3 CPU 规格；P2-001 已接入 Whisper，P3-004 已接入 BGE-M3 索引 Worker |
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
- 仓库根残留临时产物（见已知缺陷 D-012）：`.tmp-arona-render*.png`(3)、`.tmp-live2d*.png`(2)、`.tmp-core/`、`.tmp-p0-006/`、`.tmp-p0-007/`、`.tmp-p0-008/`、`scripts/__pycache__/`。其中 `.tmp-p0-006/` **不能直接删**：`embeddings.rs` 的模型根回退路径仍依赖它（D-008），需先修回退逻辑。
- `p0_008_perception_poc` bin 仍在 `Cargo.toml` 中，每次 `cargo build --bins` 都会编译；阶段 0 已完成，可考虑移除。

## 变更记录

### 2026-09-30

- **Agent 框架升级第一批（AG-001~AG-006）落地**：依据《Agentic Design Patterns》21 章调研结论（docs 未单独成文，结论已并入各项实现）实施第一批 6 项，全部通过自动回归。
  - **AG-001 提交级错误三级分类恢复**（`agent.rs`）：流错误按 瞬态（超时/网络/429/5xx）/确定性（鉴权/无效请求/MaxTurns）/未知 分类；瞬态错误仅在「本轮零工具调用且零文本输出且未取消」时静默整轮重试一次（`MAX_SUBMIT_ATTEMPTS=2`，钩子新增 `tool_calls_seen`/`text_seen` 闸门）；确定性/未知错误给可行动中文提示（鉴权→检查设置、MaxTurns→拆任务或「继续」）；失败类别回填 provider_calls（复用用量面板既有映射），attempt_count 记录真实尝试次数。状态码匹配带数字边界（`500` 不命中 `:5000`）。
  - **AG-002 计划看板**（`agent_tools.rs` + `agent.rs` + 前端）：新增免审批内置工具 `update_plan`（≤12 步、serde 严格枚举 pending/in_progress/done、空 steps 清除）；会话级 `PlanBoard` 挂 `AgentState`；事件 `plan-updated`（`agentClient` 映射 `plan.updated`，ChatPanel 详细窗输入区上方渲染 checklist 卡片，切会话清空）；SOUL_RULES 增补使用纪律（多步任务才用、完成清除）。
  - **AG-003 截断标记**（`agent_tools.rs` + `agent.rs`）：新助手 `truncate_with_notice`，应用于终端 stdout/stderr、file_read、web_fetch、delegate_task、技能结果（4000）与技能正文（1200）；hook 的工具事件输出（2000）同步加标记；截断处附「原文共 N 字」，模型可收窄命令/分段读取。
  - **AG-004 子代理升级**（`agent_tools.rs`）：`delegate_task` 新增 `acceptance` 验收判据参数；子代理最终回复要求严格 JSON（done/summary/findings/incomplete，必填字段缺失回退原文展示）；子代理整体失败返回带归因的重规划建议（不再以 Err 中断主循环）。
  - **AG-005 SOUL 行动纪律 + preamble XML 分区**（`agent.rs` + 测试）：SOUL_RULES 增「先思考后行动」纪律（连败两次必须换方法）；`build_preamble` 全部分区 XML 化（`<persona>/<rules>/<time>/<emotion_state>/<user_instructions>/<skills>/<channel_manual>`），yolo 改写改为作用于 rules 文本后包装。
  - **AG-006 机器消费输出 schema 校验收口**（`agent_tools.rs` + `proactive.rs`）：update_plan 参数、DelegateResult（done/summary 必填）、InsightDecision（typed serde 替代宽松 Value）全部结构化校验；记忆提炼候选本就 serde 逐行解析，保持不变。
  - **构建修复（ADR-0008）**：cargo 缓存清理后全量重建的所有链接产物运行即 `0xc0000139`——依赖树把 comctl32 v6-only API（TaskDialogIndirect 等）链入产物但 manifest 缺 Common-Controls v6 SxS 依赖；`build.rs` 显式注入 `/manifestdependency` 修复。排障中曾误判为 PATH DLL 遮蔽（Git Bash 环境内测试进程勿前置 perl/MinGW 目录），证据与 rejected 方案见 `docs/adr/0008-common-controls-v6-manifest.md`。
  - 变更文件：`src-tauri/src/agent.rs`、`agent_tools.rs`、`proactive.rs`、`build.rs`、`src/hermes/agentClient.ts`、`src/components/ChatPanel.tsx`、`src/App.css`、`YOU_AI_SOLUTION.md`、本文、`docs/adr/README.md`、`docs/adr/0008-*.md`（新）。
  - 验证：`cargo test --lib` **156 passed / 0 failed / 1 ignored**（基线 140 + 新增 16）；`check-rust-discipline.ps1` 零问题；`pnpm build` 通过。
  - 剩余风险：AG-002 的 checklist 卡片与 AG-005 的 XML 分区为模型行为类变更，需桌面实测（模型是否按纪律使用 update_plan、表情状态注入改标签后语气连贯性无回归）；重试路径的「零输出瞬态错误」场景需真实 Provider 故障注入验证。
- **下一任务**：AG-007~AG-011（第二批：循环外评审者、会话巩固调度、审批策略声明化、token 预算与回退、并发优化）与既有 MC-007/P8-005/ACC-001 人工验收并行待排。

### 2026-09-30（第二批）

- **Agent 框架升级第二批（AG-007~AG-011）落地**：
  - **AG-007 Codex 结果循环外独立评审**（`codex.rs`、`lib.rs`、`UsageStatsPanel.tsx`）：任务完成且结果 ≥150 字时，经 code 路由 critic 复核（结果尾部 3000 字输入、≤150 字中文结论、60s 超时、capability `codex.review` 计入 provider_calls），复核结论以「【独立复核】」附入唤醒文本注入主会话；路由未配置/评审失败按原样唤醒，绝不阻塞或吞掉任务唤醒。
  - **AG-008 记忆矛盾自动检测挂替代链**（`storage/memory.rs`、`storage/mod.rs`）：候选写入（提炼接受与 `memory_save` 同路径）时按 type+归一化 subject 查同主题活跃记忆，字符二元组 Jaccard 相似度 <0.85 视为事实变更，自动挂替代链（旧记忆 superseded + 版本原因「同主题内容冲突，新版本自动替代」），杜绝同一主题两条矛盾 active 记忆并存；完全重复仍走原 canonical 去重拒绝。**会话巩固调度经评估降级**：逐回合提炼 + 写时矛盾检测已闭环，另立调度器属重复建设（YAGNI）。修复过程中发现并规避 SQLite 陷阱：UPDATE 写入 valid_to 必须用落库后的具体时刻，'now' 字面量会触发 CHECK 约束里 julianday 的非确定性拒绝。
  - **AG-009 审批策略声明化分级**（`agent_tools.rs`、`agent.rs`、`ChatPanel.tsx`、`App.css`）：`BUILTIN_POLICIES` 声明式策略表（决策+风险等级+原因），`tool_policy()` 查询序 内置表 → 内置名单兜底（Require，防表遗漏）→ 技能名单（Auto）→ 未知（Require，MCP 等外部工具保守弹卡并注明原因）；`approval-request` 携带 `riskLevel/riskReason`，审批卡渲染风险徽标（高=红/中=黄/低=绿）与原因行，治盲批。`web_search`/`web_extract` 降为免审批（联网只读、无本机副作用）。**「外发前确认」开关经评估拒做**：桥接回复对象是已配对 owner 本人，不构成对外披露面，逐句弹卡只会伤害体验。
  - **AG-010 会话级 token 软预算**（`agent.rs`）：`ConversationRuntime.completion_tokens_total` 累计每轮 completion token，超 300k 软预算即强制历史压缩（`maybe_compress_history(force)` 跳过字符阈值），不硬中断会话，落诊断日志。**Provider 回退链降级为 backlog**：需 settings schema 增加回退路由字段 + 设置 UI，本轮不扩大范围。
  - **AG-011 web_extract 多 URL 批量**（`agent_tools.rs`）：新增 `urls` 数组参数（与 `url` 合并去重、保序、≤8 个），一次 Tavily 请求批量提取，多结果按来源分节（单节 2000 字截断带标记，总计 8000 字封顶）。**记忆召回 FTS/向量并发经评估拒做**：FTS 毫秒级、embedding 占绝对大头，并发收益可忽略，不值得把调用链改 async。
  - 变更文件：`src-tauri/src/codex.rs`、`lib.rs`、`agent.rs`、`agent_tools.rs`、`storage/memory.rs`、`storage/mod.rs`、`src/components/ChatPanel.tsx`、`UsageStatsPanel.tsx`、`src/App.css`、`YOU_AI_SOLUTION.md`、本文。
  - 验证：`cargo test --lib` **160 passed / 0 failed / 1 ignored**、`check-rust-discipline.ps1` 零问题、`pnpm build` 通过。
  - 剩余风险/backlog：Provider 回退链（待设置 schema）；AG-008 的 0.85 相似度阈值与 AG-007 复核质量需真实使用观察；免审批范围扩大后若被滥用可收紧策略表（单点改动）。

### 2026-08-24

- **全量代码审计与文档同步**：逐文件审读 Rust 后端（34 个源文件）、前端（25 个文件）、Minecraft sidecar、`scripts/`、`personas/arona/`、`docs/`，核对三份主文档与代码实际的偏差并全部修订。
  - 修订内容：`README.md` 重写「当前状态 / 核心能力 / 技术方向 / 本地开发 / 文档阅读顺序 / 开发约束」，新增运行时路径表与真实验证命令集；`YOU_AI_SOLUTION.md` 升 v2.30——架构图与运行时进程表按实际重画（新增 sidecar/桥接，删除未实现的事件总线与 Tool Worker）、模块边界表补文件名、核心事件表换成实际 emit 事件清单、数据模型表换成真实 14 张表并标注 7 张从未实现的设计表、Provider 层补硬约束常量、Live2D 参数映射修正为真实参数（本模型无 `ParamMouthForm`/`ParamEyeBall*`，视线用 `Param58/59`、Z 轴用 `Param7`）、新增「外部集成通道」「终端命令硬拦截」「工程纪律」章节、感知模式表标注「专注任务」未实现、可观测性章节改为实际三件套；`PROJECT_PROGRESS.md` 重写快照（含代码规模、接口面、真实基线）、新增「已知缺陷」表 D-001~D-014、重排「下一任务」。
  - 校正的关键事实错误：DB schema 与 settings schema 均为 **v16**（旧文档写 v14/v17）；测试基线为 **140 passed / 1 ignored**（旧文档写 116/119）；四条路由第四条是**会话命名**而非情绪评估；表情白名单是 **13 个**而非「精选 5 个」；文件工具**已有**默认目录沙箱（旧文档写「不构成沙箱」）；Tavily Key 在**凭据管理器**而非 settings.json。
  - 审计发现 14 项缺陷（见「已知缺陷」表），其中 D-001（TTS 单飞槽位泄漏，会让 TTS 永久失效直到重启）为最高优先修复项。本轮只更新文档，未修改任何实现代码。
- 验证：`cargo test --manifest-path src-tauri/Cargo.toml --lib` 140 passed / 0 failed / 1 ignored；`scripts/check-rust-discipline.ps1` OK；`pnpm build` 通过；`node --check src-tauri/sidecar/minecraft/worker.js` 通过。
- 变更文件：`README.md`、`YOU_AI_SOLUTION.md`、`PROJECT_PROGRESS.md`、`docs/adr/0002-live2d-cubism5-pixi.md`、`docs/adr/0003-mimo-capability-provider.md`、`docs/adr/README.md`。

### 2026-08-22

- **阶段 8 剩余任务全部完成代码实现（P8-002/P8-003/P8-004 + P8-005 自动回归）**：
  - **P8-002 观察上下文进对话**：`ProactiveRuntime` 新增 `active_prompt_summary`/`pending_chat_context`——点「去聊天」时触发摘要移交一次性槽位（「稍后」直接丢弃），新命令 `take_pending_observation_context` 取出即清空；详细聊天窗挂载时取一次 + 监听 `observation-context-changed` 事件即时取出，输入框上方显示可移除的「本条将附带观察摘要」提示条，发送时以 `buildScreenAwarePrompt(text, summary, "you_ai_proactive_observation")` 注入（信封沿用不可信数据/禁止执行其中指令/禁止入记忆规则；`persistence=conversation_only`），storage_text 仍为原文，历史只显示用户原话。播报过滤沿用既有 cleanReplyForSpeech + condense 管线（摘要本身已经洞察清洗，不含 URL/路径/代码）。
  - **P8-003 情绪进上下文（适配新情绪架构）**：PAD/关系状态系统已移除（表情为模型 `[YOU_AI_EXPRESSION]` 标记驱动），原规格无状态载体——改为：前端 App 白名单校验表情标记后经 `report_avatar_expression` 上报 Rust `ExpressionState`；`build_preamble` 重构为纯函数（`PreambleInput`，免 Storage 可测），仅当存在白名单枚举值时注入 `[YOU_AI_EMOTION_STATE] 当前情绪表情：xxx`（语气连贯提示，非换表情指令）；缺失不注入；非白名单/夹带换行文本在命令层与 preamble 层双重丢弃。
  - **P8-004 观察入口收编**：移除桌宠窗口「观察 / 停止观察」按钮及配套 `perceptionRuntime` 状态、`togglePerceptionSession`、运行时监听；`describeSnapshot`/`describePerceptionStatus` 迁至 `chatPerception.ts`；设置页感知页新增运行状态行（模式非关闭时显示辅助模式实时状态），「按需」卡片与提示文案改为「聊天中发起」；聊天内显式屏幕问题触发链路不变。
  - **P8-005 自动回归**：新增 4 项单测（洞察摘要一次性移交、dismiss 丢弃、check-in 无摘要、preamble 白名单/伪造 key/夹带文本注入对抗）；既有洞察清洗（URL/路径/超长/围栏归一）与启发式门（敏感场景/驻留/去重/并发）回归保持通过。纪律检查修复一处存量违规：`save_tavily_api_key` 的 `reqwest::blocking` 改为 async reqwest（`validate_tavily_key` 异步化）。24h 打扰度/成本实测与真实恶意画面对抗待桌面执行。
  - 变更文件：`src-tauri/src/proactive.rs`、`agent.rs`、`lib.rs`、`cron_delivery.rs`、`src/App.tsx`、`src/components/ChatPanel.tsx`、`src/components/SettingsWindow.tsx`、`src/perception/chatPerception.ts`、`src/App.css`、`YOU_AI_SOLUTION.md`（v2.28）。
  - 验证：Rust 116 passed / 1 ignored；cargo check 零错误（存量 9 个 warning 与本次无关）；`scripts/check-rust-discipline.ps1` 零问题；pnpm build 通过。
- **全项目多轮审查 + 集中修复（审查报告 `docs/review-2026-08-22.md`，Top 8 全部修复）**：
  - **H1 技能名顶替内置工具绕过审批**：`requires_approval` 改为内置名单优先（内置需审批工具不被技能名单放行）；`build_tools` 拒绝注册与内置同名的技能工具（记诊断日志）；`import_skill`/`skill_set_enabled` 拒绝与内置工具重名的技能名。新增审批优先级单测。
  - **H2 同会话单飞 TOCTOU**：`submit` 的 streaming 检查与置位合并进同一临界区（占坑即置位），`build_agent`/写用户消息失败路径统一复位；消除并发同 key 双放行导致 history 互覆的窗口。
  - **H3 记忆召回阻塞执行器**：`MemorySearchTool::call` 的 `build_context_pack`（内含 embed_texts spawn python + 50ms 轮询，最坏 90s）移入 `spawn_blocking`。
  - **H4 终端黑名单可绕过**：子串黑名单改为语句解析级拦截——按 `;`/换行/`&&`/`||`/`|` 分段取命令名（去引号/路径/扩展名、全角字符归一），硬拦 format/diskpart/shutdown/Remove-Item -Recurse 等；删除类命令仅在递归开关（-r/-rf/-fr/-recurse//s）时拦截；reg delete/net user/sc delete 按参数判定；嵌套 `cmd /c`、`powershell -Command` 递归检查，`-EncodedCommand` 无法审计直接拦截；yolo 模式同样生效。新增 20+ 变体对抗单测。
  - **H5 审批卡盲批**：`approval-request` 事件携带截断 240 字符的 `argsPreview`，审批卡 `<code>` 区显示工具参数（无参数回退描述文案）。
  - **H6 流式看门狗**：主对话流 `stream.next()` 加 180s 读超时，超时自动按 error 收尾并复位 streaming（provider 半开连接不再卡死会话）。
  - **H7 压缩覆写竞态**：`ConversationRuntime` 加 `history_version`，摘要压缩在取出时记版本、收尾时版本不一致即丢弃压缩结果（不再用旧快照覆写压缩期间完成的新轮次）。
  - **H8/M2 前端 isStreaming 卡死 + 观察摘要跨会话泄漏**：`selectConversation` 切走/新建时同步复位 `activeRequestId`/`lastProgressAt`/`isInterrupting`（此前只清 ref 不清 state，输入框永久禁用只能重开窗口），并清空 `pendingObservationContext`（P8-002 一次性语义恢复）。
  - **Medium**：M1 Tavily Key 迁入 Windows 凭据管理器（启动自动迁移并清空 settings.json 明文字段，字段仅为反序列化兼容保留）；M3 cron 改「先认领（advance）再投递」at-most-once（消除 emit/advance 非原子崩溃重复投递），移除冗余全局投递锁；M4 agentClient 事件订阅失败 2s 退避自愈重订阅；M5 诊断日志超 512KB 整体轮转为 .old；M6 file_read/file_write 在配置默认工作目录时强制路径前缀约束（词法绝对化 + 大小写不敏感比较）；M7 删除 AgentEngine 9 个与 lib.rs 命令层平行的 dead 方法与 ApprovalSlot/pending_approval/active_streaming 死字段；M9 详细窗口 800ms 历史轮询与任务面板 5s 轮询加 in-flight 守卫（面板折叠时跳过 cron 查询）；M10 记忆信封注入前剥 `[YOU_AI`/`[/YOU_AI` 标记防信封逃逸；M12 主动观察摘要与按需观察合并为单一屏幕信封（消除嵌套）；M13 MCP 首连加异步互斥防双连。Low：CSP 移除 Hermes 时代 `ws://127.0.0.1:9120`；UsageStatsPanel 移除 emotion.appraisal/chat.stream 残留标签（补 agent.chat/agent.session_title）；proactive 序号改 saturating_add。
  - **文档纠偏（H10）**：README 与本文「正在进行/下一任务/阶段状态」按 rig 内核事实重写；schema 版本更正为 v16；模型路由更正为 code/vision/tts/session_title（情绪评估路由已随 P5 退役）。
  - **遗留（接受/后续排期）**：H9 屏幕感知敏感分类仍依赖进程名白名单 + `IsPassword` 遮罩（非名单进程明文内容会整帧上传，属设计级限制，需应用清单与内容级检测另行立项）；M8 测试缺口部分补齐（审批优先级/终端解析/路径约束已补，storage/cron 与会话删除回归待补）；M11 「摘要不进长期记忆」仍为流程约定；M6 残余：default_directory 未配置时文件工具不限制路径；M13 残余：MCP 无鉴权字段。
  - 变更文件：`src-tauri/src/agent.rs`、`agent_tools.rs`、`skills.rs`、`lib.rs`、`memory_bridge.rs`、`mcp.rs`、`proactive.rs`、`settings.rs`、`cron_delivery.rs`、`storage/cron.rs`、`tauri.conf.json`、`src/hermes/agentClient.ts`、`src/components/ChatPanel.tsx`、`TaskStatusPanel.tsx`、`UsageStatsPanel.tsx`、`README.md`、`PROJECT_PROGRESS.md`。
  - 验证：Rust 119 passed / 1 ignored（新增 4 项：审批优先级、终端变体拦截、终端放行、路径沙箱）；cargo check 零错误（4 个存量 warning）；`scripts/check-rust-discipline.ps1` 零问题；pnpm build 通过。
- **HiyoriAI 三阶段升级立项 + 阶段一「Codex 外部编码 Agent」落地（设计文档 `docs/upgrade-2026-08-22-hiyori-features.md`）**：参考 luckui/HiyoriAI（Electron+TS，仅借鉴协议与架构，代码全部 Rust 重写）。调研关键结论：HiyoriAI 实际接入方式是 spawn `codex app-server --stdio` 常驻子进程跑换行 JSON-RPC（非 README 宣称的 codex-sdk），支持 thread/start|resume、turn/start|interrupt、thread/list——比 `codex exec --json` 能力强，被本阶段采用。落地内容：
  - **`src-tauri/src/codex.rs`（新）**：`CodexManager`（懒启动 app-server、60s 崩溃退避、进程退出清槽待下次重建）+ 手写 JSON-RPC 客户端（pending map + 30s 超时 + 服务端反向请求一律回 method-not-found；stderr 持续消费防 Windows 管道写满死锁）+ 会话路由器（scope key = conversation+cwd 规范化，resume-first：显式 thread > scope 内已有 > 目录下恰有一个近期任务自动恢复 > 多个返回候选让用户选）+ 通知映射（turn/started、item/agentMessage/delta、item/completed、turn/completed、thread/status/changed、error）+ 完成/失败/中断时发 `coding-agent-result` 事件唤醒主 Agent（【异步结果通知】文案协议）。协议解析全部宽松多形态兼容（app-server 协议未公开定稿）。
  - **工具**：`coding_agent`（send/status/sessions/stop；send 走既有审批卡——审批门在本工具调用处，Codex 侧强制 approvalPolicy=never+danger-full-access 无人值守）与 `codex_projects`（list_projects/list_tasks/resolve_project，只读免审批）；均入 builtin_tool_names（技能/MCP 同名拒绝注册）。
  - **存储**：迁移 v16 新增 `codex_sessions` 表（线程绑定/状态/结果归档）；持久化失败降级为仅内存跟踪不阻断任务。
  - **设置**：`settings.codex`（enabled/executable/model/effort）+ 命令 `get_codex_settings`/`save_codex_settings`/`codex_session_history`（executable 热更新生效于下次 spawn）；AgentSettingsDialog 新增「Codex 编码委派」区块（开关 + 可执行路径/模型/推理强度）。
  - **前端唤醒**：ChatPanel（detail 变体）监听 `coding-agent-result`——目标是当前活跃会话且空闲时自动 `send(wakeupText)` 注入一轮让阿洛娜转述结果；否则落提醒气泡。`send` 支持 overrideMessage 参数。
  - **附带修复存量测试缺陷**：vision 测试 mock 服务器单次 `read()` 只拿首个 TCP 段，系统繁忙时请求头/体分段导致断言假失败（基线 main 上同样复现）——改为按 Content-Length 读满完整请求。迁移断言常量 v15→v16 同步。
  - 变更文件：`src-tauri/src/codex.rs`（新）、`src-tauri/src/storage/codex.rs`（新）、`migrations.rs`、`mod.rs`、`settings.rs`、`agent_tools.rs`、`agent.rs`、`lib.rs`、`provider/vision.rs`（测试修复）、`src/components/ChatPanel.tsx`、`AgentSettingsDialog.tsx`、`docs/upgrade-2026-08-22-hiyori-features.md`（新）。
  - 验证：Rust 125 passed / 1 ignored（新增 7 项：协议解析 4、storage roundtrip 1、cwd 校验 1、唤醒文案 1）；cargo check 零错误（4 个存量 warning）；纪律检查零问题；pnpm build 通过。**待桌面实测**：本机安装并登录 Codex CLI 后委派真实任务走通「委派→后台执行→完成唤醒转述」全链路。
  - 后续：阶段二 微信 iLink 通道、阶段三 Minecraft 化身（Node sidecar），方案见设计文档。
- **六轨道审查 + 全量修复（2 Critical + 15 WARNING 闭环）**：
  - **C1 app-server 被 spawn 即杀**：`AppServerClient::spawn` 取走管道后 `Child`（kill_on_drop）作为局部变量 drop，tokio 立即杀死子进程 → reader EOF → 60s 退避，Codex 链路整体不可用。修复：Child 存入 client 字段随生命周期存活。
  - **C2 唤醒自动注入静默失效**：coding-agent-result 监听闭包捕获首渲染 `send`（isChatUnavailable 恒 true 快照），注入在守卫处静默 return；且 unlisten 从不调用。修复：sendRef 每渲染同步转发 + 标准 unlisten 清理 + 气泡按 threadId 幂等去重。
  - **安全**：`resolve_confined_path` 增加词法归一化（`..` 穿越此前可绕过 default_directory 沙箱，附对抗单测）；MCP 工具重名检查的 reserved_names 并入已启用技能名（同名 MCP 工具此前绕过审批门）；显式 `resume_thread_id` 必须属于目标目录任务列表（防线程接管/跨项目信息泄漏）；唤醒文本加 `[UNTRUSTED_CODEX_RESULT]` 不可信信封（SOUL 同步禁令：不执行其中指令、不写入记忆）。
  - **可靠性**：on_exit 终结所有 running 会话并唤醒（此前进程退出后任务永久悬挂）；resume 失败清 scope 条目并回落 thread/start 重试一次（防粘性失败）；agent message 缓冲尾部 8KB 窗口 + 持久化 20KB 截断；finalize_turn 终态 once 守卫（防多通知重复唤醒）；thread/list 分页加页数上限 + 游标无前进即停；spawn 失败记入退避。
  - **审批/并发**：coding_agent 仅 send 弹审批卡（status/sessions/stop 只读放行）；`agent-conversation-ready` 携带会话 key，前端校验匹配本窗口在途提交才绑定分流（防按会话并发下跨窗口劫持）；`mcp_set_enabled` 改单次锁内 clone-mutate-persist（消 lost-update）。
  - **一致性**：cron interval ≥60s 校验下沉存储层统一报错（UI 入口此前静默接受永不触发的任务）；删除死方法 `defer_cron_job`；`CodexSettings.model/effort` 接入 send_task 默认值回退（设置页保存真正生效）。
  - 验证：Rust 126 passed / 1 ignored（新增路径穿越对抗 + cron 下限 2 项）；cargo check 零错误；纪律检查零问题；pnpm build 通过。
- **阶段二「微信 iLink 移动通道」落地（设计文档阶段二）**：参考 HiyoriAI wechat.ts 协议实现，全部 Rust 重写（reqwest，无 WebSocket）。
  - **`bridge/wechat.rs`（新）**：iLink HTTP 协议层（getupdates 35s 长轮询/40s 客户端超时、sendmessage 4000 字符分片+350ms 片间延迟、sendtyping、get_bot_qrcode/get_qrcode_status 扫码登录：wait→scaned→scaned_but_redirect 换 host→confirmed，QR 过期自动刷新上限 3 次、总时限 8 分钟）；`get_updates_buf` 游标每次响应即持久化防重放；context_token 按用户缓存（回复路由关键）；连续 ret!=0 ≥3 判定凭证失效停线并通知（补 HiyoriAI 空白）；长轮询超时不计失败。
  - **凭据安全**：bot_token 存 Windows 凭据管理器（keyring），账号元数据/游标/context_token 落 app_data JSON（非密）；**白名单配对**（HiyoriAI 无此防护）：首个发消息的用户自动配对为 owner 并持久化，此后只响应 owner，其他用户只回一次拒绝提示。
  - **会话桥接**：`AgentState` 新增 `completion_tx` 广播（进程内完成通知，submit 三个终态点同步发送）；微信消息打标 `[来源：微信 | 用户：xxx]` 进每用户一条持久会话（key=`wechat-{uid}`），同步等待完成（300s 上限）拿回复分片发回；回复同走审批/单飞/事件体系（桌宠端可见可审批）。
  - **设置页**：微信区块（扫码登录 QR 内联展示/开关通道/解除绑定+清凭据）；命令 get/save_wechat_settings、wechat_login_start、wechat_unpair；启动时 enabled+有凭据自动上线。ProviderState 改 Arc 托管（55 处签名机械替换）供桥接共享。
  - 变更文件：`src-tauri/src/bridge/{mod,wechat}.rs`（新）、`agent.rs`（CompletionNotice）、`settings.rs`、`lib.rs`、`cron_delivery.rs`、`Cargo.toml`（qrcode）、`AgentSettingsDialog.tsx`。
  - 验证：Rust 129 passed / 1 ignored（新增分片/文本抽取/QR 生成 3 项）；cargo check 零错误（4 存量 warning）；纪律检查零问题；pnpm build 通过。**待实测**：真实扫码登录 + 手机端对话全链路。
  - v1 未做（文档已记）：语音回复 SILK 编码（Rust 无成熟 crate，降级路径预留）、Codex 异步结果主动推送微信（当前唤醒只到桌面对话）、媒体文件收发。
- **阶段三「Minecraft 化身」落地（设计文档阶段三，Node sidecar 方案）**：参考 HiyoriAI electron/minecraft 协议形状。
  - **`src-tauri/sidecar/minecraft/`（新，Node 包）**：worker.js 实现 stdio JSONL 协议（command/response/event），actions=discover/connect/disconnect/status/snapshot/say/follow/stop/execute-action(goto/come/collect-block)/cancel-action；LAN 发现走 224.0.2.60:4445 组播 MOTD 解析 + TCP 探测（localhost 优先）；mineflayer 插件 pathfinder/collectblock/pvp/auto-eat；内置反射：auto-eat 饱食反射、水下氧气上浮、6 格内敌对生物自动反击；事件流 chat/players/death/disconnected/oxygen-danger/food-shortage。依赖需 `npm install`（mineflayer 全家桶）。
  - **`src-tauri/src/minecraft.rs`（新）**：MinecraftManager 懒启动 Node sidecar（PATH/设置路径探测，30s 崩溃退避，CREATE_NO_WINDOW）；JSONL 命令/响应/事件分发（pending map + 30s 命令超时，connect/collect 专用更长超时）；事件透传 `minecraft-event` 到前端。
  - **游戏聊天桥接**：游戏内玩家聊天 → 持久会话（key=`minecraft`）打标 `[来源：Minecraft | 玩家：xxx]` → completion_tx 等待回复（300s 上限）→ say 广播回游戏（240 字符截断）；同玩家 4s 防抖。
  - **工具**：`minecraft_companion`（12 个 action）入 builtin_tool_names；审批门特判：discover/status/snapshot 只读免审批，世界内动作（connect/say/follow/goto/come/collect 等）走审批卡。AgentConfig 增 minecraft 字段，settings.minecraft.enabled=false 时不注册。
  - **设置**：minecraft（enabled/nodePath/botName）+ get/save_minecraft_settings 命令 + 设置页「Minecraft 化身」区块（启用开关/Node 路径/游戏名/连接状态/依赖安装说明）。
  - 验证：Rust 129 passed / 1 ignored；cargo check 零错误（4 存量 warning）；纪律检查零问题；pnpm build 通过；worker.js 语法校验通过。**待实测**：真实进世界 + 游戏内对话全链路（需本机装 Node + npm install + MC 开局域网）。
  - v1 未做（文档已记）：patch-package 四个补丁（pathfinder 水方块块支撑等，复杂动作稳定性）、多步 goal 执行器（v1 只有原语动作）、结构化环境感知富化、sidecar 打包进安装包（当前需源码目录有 sidecar）。
- **三子代理并行审查 + 汇总修复（阶段一/二/三各一轨）**：
  - **Codex 轨（Critical 1 + Warning 7）**：C initialize 握手竞态——改为 spawn 内 block_on 同步完成（15s 超时）+ 补发 initialized 通知，业务请求不再可能与 initialize 竞争 stdin；turn/start 失败兜底（interrupt + 登记 failed 会话防孤儿任务）；同 scope 提交加串行锁防并发 resume/建线交错；唤醒信封中和 `[/UNTRUSTED_CODEX_RESULT]` 防逃逸、改取尾部 1500 字符；update_config 复位 last_failure（修设置热更新误触 60s 退避）；唤醒注入改 storageText 占位（不可信结果不入历史/记忆管线）；气泡 id 加时间戳（多轮委派不再被去重吞掉）；出站 RPC/通知补 jsonrpc 版本字段。
  - **微信轨（Critical 1 + Warning 6）**：C 超时检测失效（reqwest Display 不含 timeout 字样，空闲长轮询会被误判凭证失效停机）——ilink_post 改 ILinkError 枚举分类（Timeout/Network/Http/Parse），超时不计失败、网络错误只退避不推进鉴权判定；退出落盘校验账号未被解绑（防已删状态文件复活污染换号）；停止信号覆盖回复发送前检查；配对优先绑定扫码登录 ilink_user_id（首条消息自动配对仅作登录信息缺失时的回退）；wechat-status 事件接入设置页实时显示掉线原因；日志脱敏（masked_id 字符切片防 panic、入站内容只记长度）；sendmessage 缺失 context_token 时省略字段而非发 null。
  - **Minecraft 轨（Critical 2 + Warning 9）**：C connect 超时僵尸 bot——超时清场 quit+cleanup、spawn 回调校验 bot 实例身份防 resolve 已断开连接；C 发布包缺 sidecar——**记录为已知限制**（当前仅开发机可用，打包需随 bundle 附带 node_modules 或 esbuild 单文件，列入 backlog）；氧气反射改状态机（进低氧只发一次事件）；update_config 仅 Node 路径变化才重建且标记主动关闭不计崩溃退避（修保存设置误杀化身+30s 封锁）；游戏聊天改每玩家串行队列（合并积压不丢消息、不撞单飞守卫）；follow 定时器每轮取最新实体引用、cancel-action 连带停跟随；pvp 反射加脱离（目标失效/>12 格即 stop，扫描降频至每 10 tick）；删除 snapshot 全量方块死代码；uncaughtException/unhandledRejection 改退出进程交给 Rust 自愈重建；package.json 显式声明 minecraft-data；玩家消息打标升级为显式不可信声明（SOUL 同步）。
  - 验证：Rust 129 passed / 1 ignored；cargo check 零错误（4 存量 warning）；纪律检查零问题；pnpm build 通过；worker.js 语法校验通过。
  - **Backlog（审查建议项，未在本轮修复）**：聊天窗关闭期间 Codex 结果丢失补偿查询；终态会话内存清理；junction/symlink 穿越声明；qr_login 防重入；sidecar 打包发布方案；语音回复 SILK；多步 goal 执行器。
- **微信端适配优化轮（实测反馈驱动）+ 两处实测 bug 修复**：
  - **修：conversations.key UNIQUE 冲突**——桥接/重启后引擎是全新实例（运行时映射为空），submit 直接 create_conversation 撞已有 key；修复为 runtime.id 为空时先 `resume_conversation(key)` 复用、无才创建（agent.rs submit）。
  - **修：回复格式突兀**——模型按 SOUL 输出 `[YOU_AI_SPEECH]播报[/YOU_AI_SPEECH]正文`，桥接裸发导致标记字面量+播报句重复出现在微信；新增 `bridge::clean_bridge_reply`（剥 SPEECH/EXPRESSION 标记、有正文丢弃播报段、连字符变体兼容、未闭合兜底）。
  - **Markdown→纯文本降级**：微信/游戏聊天栏不渲染 MD——围栏代码块去围栏行保留代码体、行内反引号剥壳、`[text](url)`→「text（url）」、粗斜体符号剥除、标题井号剥除、无序列表 `-/*`→`•`、3 行以上连续空行压成 1 行。
  - **错误人话化**：Provider 英文堆栈式错误（如之前直发的 401 JSON）改 `friendly_bridge_error` 分类翻译（密钥失效/限流/超时/单飞占用/网络连接失败，未知错误截断原文），中文物料发给用户。
  - **长度适配**：单条消息上限 4000→1600 字符（手机阅读节奏，分片逻辑不变优先换行切）。
  - **媒体消息兜底**：owner 发图片/文件/视频时回一句能力说明（「看不懂图片和文件，发文字或语音」），非配对用户不回防骚扰；语音仍走服务端转写不受影响。
  - SOUL 同步：微信/Minecraft 通道回复直接输出纯文本、不加 SPEECH/EXPRESSION 标记（源头减少清洗负担）。
  - 验证：Rust 140 passed / 1 ignored（新增降级/链接/空行压缩/错误翻译等 6 项单测）；纪律检查零问题。
- **MC 实测排障轮（panic 观测钩子立功）**：
  - **修：周期性 panic 杀回复任务（「有时不回复」根因）**——`agent.rs:893`/`cron_delivery.rs:100` 两处漏改的裸 `app.state::<crate::ProviderState>()`（此前批量替换只匹配了无 `crate::` 前缀写法），每次会话命名/定时任务 tick 即 panic；panic 所在任务被杀导致在途回复静默丢失。已改 Arc 托管查找。
  - **修：桥接会话缺工具**——游戏内/微信会话的 agent_config 传了 None，模型只能回答「我没有操作 Minecraft 的能力」；现注册完整工具集（minecraft_companion/coding_agent）。
  - **修：游戏内指挥撞审批卡**——follow/collect 等世界内动作原需桌面审批，用户在玩游戏没人点批准动作永久挂起；现 minecraft/wechat 桥接会话内 minecraft_companion 自动放行（terminal/file 等危险工具仍审批）。
  - **修：connect 超时竞态**——进世界加载慢于超时会「Rust 判失败、worker 已进世界」状态分裂；超时放宽至 60s + 失败后查 status 自愈。
  - **修：sidecar 插件加载崩溃**——mineflayer-auto-eat v5 导出形态变化导致 `plugin needs to be a function`；safeLoadPlugin 兼容函数/{plugin}/{default} 三形态并跳过失败插件；服务端版本不支持的报错翻译为可行动中文提示（当前 mineflayer 最高支持 1.21.11，26.x 版本世界无法进入）。
  - **观测**：lib setup 安装 panic 钩子落盘诊断日志（本次即靠它定位）；package.json 修正三个不存在的依赖版本号（mineflayer-collectblock@^1.7.0 不存在等）。

### 2026-08-01

- **P7-006 端到端验收 + 根因修复（桥接从未生效）**：验收发现「召回成功」假象——跨会话答对测试事实的是 **Hermes 自带明文记忆**（`home/memories/USER.md`，agent 自主读写），而项目桥接的诊断日志全空。逐层二分（启动标记打通诊断信道 → 前端钩子证明 handler 正常 → 两个记忆命令均未到 Rust）定位根因：**Tauri 命令参数为单 `input` 结构体时前端必须传 `{ input: {...} }**，`build_hermes_memory_candidates` 两处调用漏了包裹层 → 反序列化失败被静默 catch/void 吞掉（设置页纠正/删除写法正确未受影响）。修复后全链路验证：提炼写库 ✓、召回注入 ✓（`recalled=3 injection_len=418`）、设置页删除 ✓。过程中给记忆链路加了持久诊断（`memory-extraction.log` 落盘日志，保留）。变更文件：`src/components/ChatPanel.tsx`、`src-tauri/src/lib.rs`、`src-tauri/src/memory_bridge.rs`。
- **P7-007 MCP 记忆服务落地（用户确认架构方向：改结构不换内核）**：解决「Hermes 明文记忆 vs 项目加密记忆」双系统冲突——功能重叠且治理冲突（明文落盘、无删除语义、绕过分级审计）。方案：新二进制 `you-ai-memory-mcp`（链接 lib rlib 复用 Storage/embeddings；手写 ndjson JSON-RPC 协议实现 initialize/tools/list/tools/call/ping，零新依赖）暴露 `memory_search`（与发送前召回完全同源的 FTS+向量融合+阈值过滤）与 `memory_save`（走 `create_memory_with_candidate_audit` 校验去重审计，写后内联补向量索引）；`write_runtime_config` 托管注入 `mcp_servers`（指向主程序同目录 exe）+ `toolsets`（增 you-ai-memory 别名）+ `memory: {char_limit: 0}`（Hermes 原生记忆硬阉割）；SOUL 禁用原生 memory 工具、引导主动 MCP 存取。可见性改造：storage/embeddings 模块及所需类型方法 pub 化；`PRAGMA busy_timeout=3000` 支持跨进程 WAL 写入。实测：协议冒烟通过、Hermes 注册 2 工具、agent 对「我在学日语备考 N3」**主动调用 memory_save**、追问时**主动 memory_search** 并答对。变更文件：`src-tauri/src/bin/you_ai_memory_mcp.rs`（新）、`Cargo.toml`、`lib.rs`、`storage/mod.rs`、`storage/memory.rs`、`embeddings.rs`、`hermes_runtime.rs`、SOUL.md。验证：Rust 116 passed / 1 ignored；tsc 通过。
- 修复模型端空完成无提示：MCP 记忆使 agent 每轮多一次工具循环，叠加桥接提炼，SenseNova rpm 限流（429）时 Hermes 三轮秒级重试耗尽后端到端返回零内容，前端此前无声无息。现在 message.complete 空回复且非失败态时把等待气泡替换为可操作的错误提示（建议稍后重发）。变更文件：`src/components/ChatPanel.tsx`。
- SOUL 新增 clarify 禁令：`clarify` 交互工具会让会话干等桌宠界面无法回答的提问（实测「今天天气怎么样」卡死 2 分 10 秒），规则改为直接在正文提问或按合理假设执行。Rust 常量与磁盘 SOUL.md 同步。

- **阶段重规划（用户确认）**：新阶段 8 定为「宠物智能」，目标是把感知/记忆/情绪管线接到行为上（P8-001 主动观察交流：P4-006 辅助摘要→本地启发式决策门→LLM 开口判断→P5-007 治理门→小提醒卡片；P8-002 观察上下文进对话；P8-003 情绪进上下文；P8-004 移除桌宠观察按钮、按需观察收归聊天；P8-005 阶段验收）。原阶段 8「巩固与发布」顺延为阶段 9。前置项：阶段 7 验收关闭。变更文件：`PROJECT_PROGRESS.md`、`YOU_AI_SOLUTION.md`（v2.26）。
- 修复重度工具会话再次触发 WebView2 OOM（创建整个前端项目时页面崩出 Out of Memory）：此前的 memo+节流只覆盖文本流，新加的 diff 功能成为新内存源——`<details>` 折叠时子元素照样完整渲染，几十份全文件 diff 的 react-diff-view DOM 同时存在直接撑爆渲染进程，崩溃后 WS 断开导致后续消息「不回复」。修复：① diff 改懒渲染（`LazyDiffDetails`，用户展开才解析渲染）；② 单条 diff 超 1500 行截断。变更文件：`src/components/ChatPanel.tsx`。验证：tsc 通过；同类会话不再触顶待用户人工确认。
- 修复运行时注入通知渲染成用户气泡：Hermes 后台进程完成时往会话注入 `[IMPORTANT: Background process ...]` 等内部通知（role=user，给 agent 看的），UI 原样显示为蓝色用户气泡。排查运行时 `process_registry.py` 确认共 4 种注入格式（完成/被杀/丢失、watch 命中、watch 停用通用通知、`[ASYNC DELEGATION (BATCH) COMPLETE]` 子代理回注），`toChatMessages` 与会话预览统一过滤。变更文件：`src/components/ChatPanel.tsx`。验证：tsc 通过。残留风险：未来 Hermes 升级若引入全新前缀的注入消息需再补正则。
- 修复「直接不回复」（流式标记卡死）：WebView 崩溃/整页重载中断 submit 收尾，把 Rust 侧共享 `isStreaming` 永久卡在 true，详细窗口历史轮询被 `sharedConversationStreaming` 条件永久挡住，服务端已完成的回复刷不出来、输入被禁用。修复：本地空闲时每 15s 用 REST `/api/sessions` 校验会话真实活性，不活跃则判定标记过期、清除并恢复轮询（1.5s 首次检查）。变更文件：`src/components/ChatPanel.tsx`。验证：tsc 通过；服务端确认当时任务真实在跑且已完成。
- 语音播报过滤技术内容（两层）：① SOUL 播报文案规则改为纯口语，严禁路径/盘符/命令/代码/URL/带扩展名文件名/英文标识符，必须提及时用「刚才那个项目」等代称（Rust 常量与磁盘 SOUL.md 同步更新）；② `cleanReplyForSpeech` 兜底：Windows/Unix 路径→「这个目录」、`npm run xxx` 等命令→「相关命令」、带扩展名文件名→「文件」，对进行中的会话立即生效。变更文件：`src-tauri/src/hermes_runtime.rs`、`hermes-runtime/home/SOUL.md`、`src/components/ChatPanel.tsx`。验证：tsc 通过、Rust 116 passed / 1 ignored。
- 技能商店默认折叠：Agent 设置的技能商店区改为默认折叠（标题行展开/收起按钮），featured 列表首次展开时才拉取，避免打开设置多一次市场请求。变更文件：`src/components/AgentSettingsDialog.tsx`、`src/App.css`。验证：tsc 通过。
- 修复「你好啊」无回复（非 API 问题）：切换 DeepSeek 官方 API 后链路实际全程正常（服务端两轮均成功、回复已入库、前端 handler 收到 129/108 字符完整内容），真因是官方模型只写 `[YOU_AI_SPEECH]` 开头标记**不写闭合标签**（SenseNova 会写），`splitSpeechMarker` 对未闭合标记返回空 body → 气泡存在但不可见。修复：未闭合时剥离开头标记按正文显示（流式期间暂显文案、闭合后自动归位；无标记走精炼播报兜底）。变更文件：`src/components/ChatPanel.tsx`。验证：tsc 通过。
- **P8-001 主动观察交流（代码完成，待桌面实测）**：链路为辅助观察视觉摘要 → 本地启发式决策门（`ObservationInsightGate`：场景必须 Standard 双保险、同窗口驻留 ≥10 分钟、摘要 ≥12 字符、相同摘要 30 分钟去重、判断不并发；观察模式切换重置门状态）→ LLM 开口判断（code 路由，temp=0，能力名 `proactive.observation_insight` 计入调用记录；输入仅摘要+驻留分钟数且明示为不可信数据；输出严格 JSON `{"speak","message"}`，清洗规则：≤80 字、「老师」开头自动补齐、含 URL/反引号/盘符路径一律丢弃）→ 治理门投递（复用 P5-007：安静时段/24h≤2 次/4h 间隔/8h 冷却/不抢焦点/会话满 30 分钟；`pending_insight` 单槽位，活动提醒或待投递洞察存在时不覆盖）。`ProactivePrompt.message` 改 String 并预留 `context_summary`（P8-002 用）；前端轮询/卡片零改动，第一版不语音播报、不自动展开聊天窗。判断全链路失败只记诊断日志不影响观察主链路。变更文件：`src-tauri/src/proactive.rs`、`src-tauri/src/lib.rs`、`src/App.tsx`、`src/components/SettingsWindow.tsx`（文案）。验证：Rust 120 passed / 1 ignored（新增门控/解析/投递 4 项测试）；tsc 通过。待实测：24h 打扰度与判断成本归入 P8-005 验收。
- **MCP memory_delete 工具 + 设置页删除失败排查**：用户反馈聊天里「删记忆删不掉」——根因是 P7-007 MCP 服务只暴露了 search/save 两个工具，agent 物理上无法删除（SOUL 还宣称可彻底删除）。新增 `memory_delete`：删除是高精度场景，**只用关键词索引召回（不融合向量，避免相关度噪音挤掉目标）**、不设置信度/重要度门槛、agent 仍碰不到 sensitive/restricted；命中唯一才执行 `hard_delete_memory_chain`（该方法与 `MemoryDeletionReceipt` pub 化），多命中返回候选要求缩小范围。SOUL 补删除规则：先 search 定位→原文给用户确认→再 delete，失败如实告知。联调实证跨进程（主程序+常驻 MCP 进程持有 DB）彻底删除成功，排除 DB 锁假设。设置页「确认彻底删除没反应」同步修复：错误此前渲染在被模态遮住的列表区（表现为点了没反应），现改为弹窗内红框提示并写诊断日志；`hard_delete_memory` 增加进入/结果 diag_log。变更文件：`src-tauri/src/bin/you_ai_memory_mcp.rs`、`src-tauri/src/storage/memory.rs`、`src-tauri/src/hermes_runtime.rs`、SOUL.md、`src-tauri/src/lib.rs`、`src/components/MemoryManager.tsx`、`src/App.css`。验证：Rust 120 passed / 1 ignored、tsc 通过、MCP 冒烟（list/唯一删除/多命中拒绝）通过。

### 2026-08-05

- **会话 AI 命名（用户需求：所有会话都叫「阿洛娜会话」不合理）**：新增独立「会话命名」模型路由（设置 → 模型与服务 → 第 5 张路由卡，图标 Hash）——新会话**首轮完成后异步**用该路由总结标题（≤12 字，prompt 明确"直接输出标题"），未配置时回退 Agent 推理路由、两者都未配置则跳过（保持默认名）。条件：仅首轮（≤2 条消息）且标题仍为默认/空（不覆盖用户重命名）。实现：`ModelRouteId` 加 `SessionTitle` 变体（ALL/id/label/parse/route/route_mut/凭据/环境变量全链路）、`ModelRoutes` 加 `session_title` 字段（serde default + 两处初始化）、storage `rename_conversation`、agent.rs `maybe_title_conversation`（提交完成后 spawn，路由选择 session_title→code 回退，key 同链回退）、事件 `conversation-title-updated {sessionId, title}`（前端更新历史列表标题）；前端 `ModelRoutingManager` 路由定义加卡 + `SettingsWindow` 能力行加「会话命名」。验证：Rust 127 passed / 1 ignored、cargo check 零错误、pnpm build 通过、纪律检查零问题。
- **问题复盘与预防机制（综合研究 08-04~05 反复问题，落地 6 类根因模式防护）**：新增 `docs/incident-retrospective.md` 归纳根因模式与预防规则——① 前后端契约无单一事实源（命令名/参数形状/事件字段/ID 格式不匹配 ×4）→ 规则：invoke/事件必须走 agentClient + normalizePayload，ID 唯一用持久会话 ID；② 异步/阻塞纪律（tavily blocking client、blocking_lock ×2 panic）→ 规则：async 上下文禁 reqwest::blocking/blocking_lock/block_on，阻塞 IO 用 spawn_blocking 或 async client，内部锁用 std Mutex；③ UI 守卫分散（新建/历史切换按钮 disabled={isStreaming} 遗漏 ×3）→ 新增 `src/components/chatGuard.ts` 守卫单一来源（canCreateSession/canSwitchSession 恒真=并发、canDeleteSession 任务中禁、canSubmit 同会话流式禁），ChatPanel 按钮与逻辑全部引用；④ 网络/配置环境（Tavily key 丢失、海外 API 不走系统代理）→ 设置页配置入口 + reqwest system-proxy；⑤ 时序/并发语义演进残留（事件分流 ref 时机、全局单飞→按会话残留）→ agent-conversation-ready 事件固化时序契约（文档第二节）；⑥ 上限被覆盖（multi_turn(8) 覆盖 16）→ 轮次上限单常量。自动化防护：`scripts/check-rust-discipline.ps1`（blocking-in-async / 散写按钮守卫 / 原始事件字段三查，当前零问题）；Rust 契约测试 `critical_commands_stay_registered`（31 个关键命令防漂移）+ `async_modules_forbid_blocking_calls`（4 个 async 文件禁 blocking_lock/block_in_place）。修复：`.multi_turn(8)→16`（MaxTurnError 根治）、reqwest 加 system-proxy（Tavily/海外 API 走 WinINET 代理）、事件分流 ref 提前绑定（agent-conversation-ready）。验证：Rust 127 passed / 1 ignored、cargo check 零错误、pnpm build 通过、纪律检查脚本零问题。
- **长对话摘要压缩（历史超预算后台异步压缩）**：对话历史（rig 侧消息）JSON 总长超过 24000 字符时，submit 完成后**后台异步**把最早约 60% 的消息交给 code 路由压缩为中文摘要（≤1000 字，保留重要事实/偏好约定/未完成任务与上下文线索），以 `Message::system` 摘要替换旧消息、保留最新 40%——不阻塞下一轮首 token；`compress_in_flight` 标记防并发重复压缩，压缩失败复位标记下轮重试，消息少于 8 条不压缩；纯函数 `history_split_point`（含边界单测：保留 ≥3 条、压缩 ≥4 条）。验证：Rust 125 passed / 1 ignored（新增 2 测试）、cargo check 零错误。
- **技能即工具（Skills 升级为可调用工具，用户选定方向）**：技能从「注入式模板」改为「工具式调用」——每个启用技能注册一个**动态工具**（工具名=技能名，活动卡直接显示技能名），模型在匹配场景主动调用；调用时技能正文作为指令交给**子代理**（只读工具）执行，结果返回主代理汇总，正文不再注入 preamble（按需加载，零预算占用）。preamble 只注入**轻量技能清单**（名字+一行描述，提示模型可用技能）。实现：`agent_tools.rs` 新增 `DynamicSkillTool`（name()/definition() 动态化，call 内部构建子代理执行技能正文）、`skills.rs` 新增 `build_skill_catalog`/`list_enabled_skills`（注入式 `build_skill_context` 删除）、`agent.rs` AgentConfig 携带 `enabled_skills` 完整包（工具注册 + 免审批识别，hook 按技能名集合放行）、lib.rs agent_config 装配；技能名与内置工具名冲突时跳过注册并提示。前端技能区块文案更新。验证：Rust 123 passed / 1 ignored、cargo check 零错误、pnpm build 通过。待桌面实测：启用技能后对话中让阿洛娜执行对应任务 → 活动卡显示技能名 + 子代理执行结果。
- **Agent 功能回归（Skills / MCP / 子代理 / 网页抓取 / Cron 执行类，用户确认按建议顺序全做）**：Hermes 时代移除的功能在新内核（rig）上重新实现——① **Skills 技能系统**（`skills.rs` + 前端技能区块）：本地技能包 = `skills/<name>/SKILL.md`（frontmatter + 正文），支持扫描/启停（settings v18 enabled_skills）/文件夹导入/删除；② **MCP 服务接入**（`mcp.rs` + 前端 MCP 区块）：rmcp 1.8 客户端（stdio `TokioChildProcess` / http `StreamableHttpClientTransport::from_uri`），工具经 `AgentBuilder::rmcp_tools` 静态注册与内置工具共存，连接按服务器名缓存复用、失败跳过并回报错误，settings v18 mcp_servers 配置；③ **子代理 delegate_task**（免审批，只读工具 memory_search/web_search）：独立 rig Agent 4 轮上限，结果截断返回；④ **web_fetch 网页抓取**（审批）：reqwest 直接 GET + HTML 转纯文本；⑤ **Cron 执行类任务**（schema v15 cron_jobs.task 列）：schedule_reminder 加 is_task 参数，到点跑 `run_task`（只读工具、无审批交互）后投递结果，提醒类保持投递文案；⑥ 多步强化：默认工具轮次 8→16。变更文件：`skills.rs`（新）、`mcp.rs`（新）、`agent_tools.rs`（delegate_task/web_fetch/readonly 工具集）、`agent.rs`（run_task/MCP 工具注册/轮次）、`cron_delivery.rs`（执行分支）、`storage/cron.rs`+`migrations.rs`（v15）、`settings.rs`（enabled_skills/mcp_servers）、`lib.rs`（skill/mcp 命令）、`src/hermes/skillClient.ts`+`mcpClient.ts`（新）、`AgentSettingsDialog.tsx`（技能/MCP 区块）。验证：Rust 123 passed / 1 ignored、cargo check 零错误、pnpm build 通过。遗留：R5 桌面控制 computer_use（WGC 截屏 + SendInput，强制审批）未实施，排下一轮；MCP 多服务器同名工具冲突未处理（配置层避免）；长对话摘要压缩未做（现为 40 条消息截断）。
- **Agent 内核切换：Hermes → 自研 rig 进程内引擎（用户决策「长痛不如短痛」）**：Hermes-CN-Core 冻结运行时三天内连续暴露 5 个黑盒可靠性问题（cron 调度器不启动+任务被静默清空、agent 空闲自动关闭导致事件订阅坏死、agent 宕机伴随 state.db 清零、事件通道坏死只能客户端补丁、冻结版升级打补丁），无收敛迹象。切换为 **rig 0.36.0（锁版本，进程内 tokio 工具循环）**，传输层弃 WS 改 Tauri 事件+命令（连接管理类补丁全部消失）。新增：`src-tauri/src/agent.rs`（AgentEngine：会话注册/提交流式/审批钩子/中断/单飞守卫）、`agent_tools.rs`（memory_search/memory_save/schedule_reminder 免审批 + web_search/web_extract(Tavily)/terminal(审批+禁止清单)/file_read/file_write(审批)）、`src/hermes/agentClient.ts`（事件订阅+命令封装，payload 字段归一化）、`cronClient.ts`（本地 cron 直连）；storage v13（conversations/messages 复活扩展：key/last_message_preview/tool_calls_json/role+agent）与 v14（cron_jobs 本地自调度）；cron_delivery 重写为读本表（删除 wipe 启发式/持久化去重）；设置页 AgentSettingsDialog 精简（工作目录/审批/定时任务，Skills/MCP/技能商店移除）；删除 hermes_runtime.rs、you_ai_memory_mcp.rs、gateway.ts、dashboard.ts、patch-hermes-runtime.ps1、Hermes 运行时目录与相关命令；Tavily Key 迁移至 settings.json（schema v17 加 tavily_api_key）。修复（四路审计）：yolo 模式接入工具钩子（此前纯 UI 回显）、`parse_iso_ms` 支持无 offset UTC（此前 interval/daily 任务永不投递）、会话切换不再归档（历史列表被反复归档清空的根因）、active_streaming 早退清理、双窗口单飞、工具事件透传 failed/output/toolCallId、审批拒绝/超时发失败事件并清槽、`schedule_reminder` 加 delay_minutes（「X 分钟后」→ 一次性，避免模型误用 interval 变成每分钟提醒）。验证：Rust 120 passed / 1 ignored、cargo check 零错误、pnpm build 通过。遗留：rig 版本升级需独立任务+回归；工具循环无子代理/浏览器（能力弱于 Hermes，当前使用模式不受影响）。
- **WS 事件通道坏死看门狗 + 桌宠错误气泡（用户实测：桌宠界面卡加载、聊天窗却已回复完成）**：根因——Hermes 运行时 agent 组件 08-04 20:57:56 关闭、21:11:59 懒加载重启后，**旧 WS 连接处于半死状态：请求照常应答（心跳 session.list、prompt.submit ACK 都通），但事件帧（message.delta/complete）不再推送**。前端心跳是请求型探活，检测不到事件通道坏死 → 不触发重连 → submit 的完成 Promise 永久悬挂 → quick 面板 loading 卡死；而回复已写入 Hermes 历史，详细窗口靠 800ms 历史轮询能看到回复（双窗口状态分叉）。修复：`src/hermes/gateway.ts` 新增**事件看门狗**——存在挂起提交时，60s 内收不到任何事件帧就强制 `socket.close()`，走既有重连流程（reattach + resyncCompletions 用 session.info 结算挂起提交 + session_sync 通知界面重拉历史）；任何事件帧到达即重置看门狗；completions 增删（submit/complete/error/abandon/replaceSessionId/resync）均同步看门狗状态。另补错误可见性：ChatPanel 新增 `onPetError` 回调，quick 变体提交失败与空回复两条错误路径上抛，App.tsx 气泡新增 `error` 种类（红色「出错了」卡片 30s 自动消失）。变更文件：`src/hermes/gateway.ts`、`src/components/ChatPanel.tsx`、`src/App.tsx`、`src/App.css`。验证：pnpm build 通过；应用重启后 WS 连接与 dashboard 健康。待桌面复测：连续对话 + 模拟 agent 重启场景（再次卡加载时 60s 内应自愈）。（注：此修复随 Hermes 移除而归档，新内核无 WS 连接层。）
- **语音输入结尾念字母（模型格式错误新变体排查）**：数据库与运行时日志显示模型最终输出全部规范（全库 0 处连字符），但流式期间闭合标签到达前未闭合兜底会把含 `[YOU_AI_SPEECH]` 开头的整段当正文显示（字面量裸露），且模型会用开头标签充当闭合标签或写连字符变体。修复：`splitSpeechMarker` 归一化 `YOU_AI-SPEECH`→`YOU_AI_SPEECH`（变体也能解析）、所有正文返回路径 `stripMarkerLiterals` 剥掉残留标记字面量（流式/未闭合/变体均不裸露）、`cleanReplyForSpeech` 先归一+剥离（TTS 不再念标记字母）、`stripMarkerTokens` 覆盖连字符变体；SOUL 规则明确「闭合标签必须是 `[/YOU_AI_SPEECH]`（带斜杠），绝不能重复写开头标签充当闭合」。变更文件：`src/components/ChatPanel.tsx`、`src-tauri/src/hermes_runtime.rs`。验证：pnpm build 通过；运行时 SOUL.md 已确认更新。
- **语音输入无反应排查（08-04 晚）**：4 次语音全部转写成功并提交（diag 实锤），但撞上 agent 宕机窗口（20:57:56 关闭→21:11:59 懒加载恢复），WS 请求发不出/无人应答且 quick 面板提交失败静默 → 用户看到「喊半天没反应」。会话历史随 agent 关闭被清空（state.db 20:57:57 清零，黑盒原因未查明，记忆库不受影响）。附带修复错误静默问题（见上条 onPetError）。

### 2026-08-04

- **全量审计修复（4 路并行审计 + 运行时实测，修 9 个 WARNING）**：① **sessions API 参数**：`listHermesSessionRows` 的 `order=desc` 在运行时 0.19.0 下实测 400（只接受列名），改 `order=created`，恢复 TaskStatusPanel「进行中」分组与 isStreaming 卡死恢复探测；② **diag 参数形态**：MemoryManager 传 `{input:{message}}`（命令签名是 `message`）导致硬删记忆失败诊断静默丢失，已修正；③ **重启重复提醒**：`delivered` 已投递记录持久化到 `<app_data>/cron_delivery_state.json`（时间戳键），重启不重播；④ **删除重试**：已投递的一次性任务若仍在列表，每轮轮询重试 DELETE 直到移除；⑤ **wipe 误判**：部分消失改为连续两轮确认才丢缓存；设置页删除任务时前端同步调新命令 `forget_cron_delivery` 立即丢弃（杜绝「删了还提醒」）；全部消失仍视为 wipe 保留缓存；⑥ **双播**：submit 兜底 `else if (marker.body)` 补 `speechMarkerHandledRef` 守卫，未闭合标记场景不再白做一次 TTS 合成；⑦ **滚动**：`useLayoutEffect` 依赖补 `cronBubbles`，定时提醒气泡插入即时滚动；⑧ **去重键**：`delivered` 以调度时间戳（毫秒）为键，next_run_at 字符串格式变化不再导致重复投递；⑨ **无窗口投递**：全窗口关闭时跳过投递（不标记已投递），等窗口出现后重试，避免提醒丢失。变更文件：`src-tauri/src/cron_delivery.rs`（重构 + 7 个测试）、`src-tauri/src/lib.rs`（注册 `forget_cron_delivery`）、`src/hermes/dashboard.ts`、`src/components/MemoryManager.tsx`、`src/components/ChatPanel.tsx`。验证：Rust 128 passed / 1 ignored、cargo check 零警告、pnpm build 通过。遗留 SUGGESTION 级 backlog（未修，后续排期）：sessions 汇总快照一致性、`usage_breakdown` 列名插值改枚举、`by_day` UTC 分组、`get_usage_stats` spawn_blocking、dashboard_request `..` 路径加固、UsageStatsPanel 刷新失败旧数据提示、mixed delta+terminal 完整回复、unclosed 标记启发式历史路径、unlisten 句柄、文档测试数订正。
- **定时任务桌面端自投递通道（用户实测发现：一分钟后喝水提醒无声无字）**：根因三层——① Hermes `deliver='local'` 语义是「只保存不投递」，桌面端此前**零 cron 消费代码**（必然静默）；② CN 运行时 cron 执行路径当前不可靠（本次任务 16:47:56 触发 agent bootstrap 后静默失败，无 session/无 execution 记录/无 output 文件，ticker 心跳停滞，一次性任务随后被清除）；③ agent 自作主张改的 `deliver='origin'` 对桌面 gateway 会话同样不是有效投递渠道。修复：**桌面端自建投递通道，不依赖 Hermes 投递**——新增 `src-tauri/src/cron_delivery.rs`：每 10s 轮询 `/api/cron/jobs?profile=default`，对 enabled 且 `now >= next_run_at` 且本轮调度未投递过的任务，把**任务 prompt 直接作为提醒内容**（创建任务时 SOUL 规则已要求 prompt 写成提醒文案本身）广播 `cron-reminder` 事件；内存去重（job_id→已投递 next_run_at，Hermes 更新 next_run_at 才允许再投）、删除任务清理；`get_usage_stats` 式纯函数判定 + ISO8601 解析（Rfc3339/时区偏移/Z/无小数秒）均有单测。投递三渠道：桌宠窗口提醒卡片（30s 自动消失、「知道了」按钮，`.cron-reminder`）、详细聊天窗口「定时提醒」气泡（`.chat-bubble--cron` 标签，纯 UI 不写 Hermes 历史、历史刷新后保留）、桌宠窗口 TTS 播报（quick 变体走现有 speakReply 管线，文案过 cleanReplyForSpeech）。另在 `YOU_AI_SOUL_RULES` 新增规则：创建/管理 cronjob 时不得修改 deliver 参数（桌面端会自行提醒），prompt 必须写成提醒文案。变更文件：`src-tauri/src/cron_delivery.rs`（新）、`src-tauri/src/lib.rs`（mod/状态/轮询启动/unix_time_ms pub(crate)）、`src-tauri/src/hermes_runtime.rs`（SOUL 规则）、`src/App.tsx`（卡片+监听）、`src/components/ChatPanel.tsx`（气泡+TTS+监听）、`src/App.css`。验证：Rust 124 passed / 1 ignored（新增 3 个：ISO8601 解析、到期/暂停/停用/已投递过滤、状态记录与清理）；cargo check 零警告；pnpm build 通过；运行时 SOUL.md 已含新规则。待桌面人工复测（重建一次性提醒任务 → 到点应有卡片+气泡+语音）。
- **用量统计面板（借鉴 cc-haha 的本地 token 用量趋势）**：设置页新增「用量统计」导航页（长期记忆与隐私之间）。后端 `Storage::usage_stats` 聚合 `provider_calls` 中**已结束**的调用（`started` 在途记录及崩溃残留不参与统计，避免污染计数），输出五组指标：汇总（总调用/成功/失败/取消/输入输出 token/成功调用平均延迟）、按能力、按模型、近 14 天按日趋势、失败类别分布；新增 `get_usage_stats` IPC 命令。前端新组件 `UsageStatsPanel`：四张汇总卡片、纯 CSS 每日柱状趋势图（含失败高亮）、能力/模型明细表（capability 名中文化：emotion.appraisal 情绪评估 / vision.single_frame 视觉理解 / tts.synthesize 语音合成 / memory.extraction 记忆提炼 / speech.condense 播报精炼 / proactive.observation_insight 主动观察判断）、失败类别中文映射（限流/超时/鉴权等）。纯只读元数据展示，不新增持久化、不保存对话正文。变更文件：`src-tauri/src/storage/provider_calls.rs`、`src-tauri/src/storage/mod.rs`、`src-tauri/src/lib.rs`、`src/components/UsageStatsPanel.tsx`（新）、`src/components/SettingsWindow.tsx`、`src/App.css`。验证：Rust 121 passed / 1 ignored（新增 `usage_stats_aggregate_metadata_without_content` 覆盖空库、多能力汇总、started 排除、失败类别与按日分组）；cargo check 零警告；pnpm build 通过。待桌面人工验收（数据来自真实 provider_calls，历史记录即刻可见）。
- **Hermes 原生记忆可视化编辑（用户需求）**：设置页记忆管理新增「Hermes 原生记忆（已停用）」区——P7-007 起原生记忆注入已硬禁用但文件残留不可视（`hermes-runtime/home/memories/USER.md` 存有两条旧事实），用户无法核对清理。新增 `list_hermes_memories` / `save_hermes_memory` 命令：文件名严格白名单校验（仅字母数字 `_-.` 且 `.md` 结尾，防路径穿越，含单测）、内容 ≤32000 字符、**内容清空保存即删除文件**；前端每文件一个可编辑 textarea + 保存按钮，页面明示「已停用、仅用于检查清理」。变更文件：`src-tauri/src/lib.rs`、`src-tauri/src/hermes_runtime.rs`（`runtime_root` pub 化）、`src/components/MemoryManager.tsx`、`src/App.css`。验证：Rust 121 passed / 1 ignored；tsc 通过。
- **撤销 Hermes 原生记忆设置区（用户决策）**：用户确认原生记忆三层禁用后完全失效，专门设置区属多余——全部撤销（前端区块/样式、后端 `list_hermes_memories`/`save_hermes_memory` 命令及单测、`runtime_root` 回退私有），并直接删除残留文件 `memories/USER.md`（两条旧事实，项目加密记忆已有等价信息）与 `.lock`。变更文件：`src-tauri/src/lib.rs`、`src-tauri/src/hermes_runtime.rs`、`src/components/MemoryManager.tsx`、`src/App.css`。验证：Rust 120 passed / 1 ignored；tsc 通过。
- **修复被召回过的记忆无法彻底删除（FK 约束失败）**：弹窗内错误提示立刻发挥作用，实测报「无法清除记忆正文：FOREIGN KEY constraint failed」——`memory_recall_events.memory_id` 引用 `memory_items`（ON DELETE RESTRICT，P7-006 起召回即写该表），而 `hard_delete_memory_chain` 清理链漏掉了这张表，导致任何被召回过的记忆都无法删除。修复：删除链事务内按修订链清除 `memory_recall_events`。变更文件：`src-tauri/src/storage/memory.rs`。验证：Rust 121 passed / 1 ignored；用户桌面重测删除通过。

### 2026-07-31

- 借鉴 cc-haha 落地四项能力（用户选定 1/2/4/5 项，权限五档与持久化纪律不采纳）：① **WebSocket 韧性协议**：`gateway.ts` 原先 6 次重连上限后永久放弃、无心跳、断线期间服务端已完成的任务会让 `submit()` 永久悬挂。现为无限重试（退避 1s→30s 封顶，cc-haha 同款策略）、30s 应用层心跳（浏览器 WS 无协议级 ping，用 `session.list limit 1` 轻量 RPC 代替，10s 超时强制断连——半开连接如僵尸网关进程只有心跳能发现）、重连 reattach 后 `resyncCompletions` 用 `session.info` 探测会话活性，已不活跃则主动结算挂起提交并广播 `gateway.session_sync`；ChatPanel 新增连接中断横幅（gateway.* 事件移到空闲早退之前处理，此前空闲时完全无感知）并在 session_sync 后按服务端历史重同步消息。② **桌宠任务状态面板**：新组件 `TaskStatusPanel`，按 进行中（`/api/sessions` 活跃会话，5s 轮询）/ 等待确认（本窗口 approval.request 事件，5min TTL，会话推进即清除）/ 需要注意（cron `last_status` 错误）分组展示，点击行唤起详细聊天窗口并 `hermes-conversation-selected` 跳转对应会话，默认折叠为数字角标（localStorage 记忆展开状态）。④ **代码改动 diff 卡片**：Hermes `tool.complete` 事件自带 `inline_diff`（服务端基于写入前快照生成的统一 diff，含 ANSI 码已剥离），前端捕获后挂到当前 assistant 气泡，`<details>` 折叠内用 `react-diff-view`（parseDiff 统一 diff，unified 视图）渲染；解析失败降级为 `<pre>` 原文。选型修正：cc-haha 的 react-diff-viewer-continued 吃的是 before/after 两段文本，与我们手里的统一 diff 不匹配。⑤ **技能商店 + 定时任务运行记录**：Agent 设置新增"技能商店"区（搜索/featured 列表 → `/api/skills/hub/search|sources`，每行可预览 SKILL.md、安全扫描 `/scan` 显示 policy/verdict/findings、安装 `/install` 后轮询 `/api/actions/{name}/status` 至多 60s 再 `skills.reload` 刷新本地列表，已安装显示徽标）；定时任务行新增上次执行状态/错误展示与"运行记录"展开（`/api/cron/jobs/{id}/runs`），点击某次运行在聊天窗口打开该会话。变更文件：`src/hermes/gateway.ts`、`src/hermes/dashboard.ts`、`src/components/ChatPanel.tsx`、`src/components/ChatDiffViewer.tsx`（新）、`src/components/TaskStatusPanel.tsx`（新）、`src/components/AgentSettingsDialog.tsx`、`src/App.tsx`、`src/App.css`、`package.json`（+react-diff-view）。验证：`pnpm build` 通过、Rust 116 passed / 1 ignored。已知边界：Hermes WS 事件按会话路由到所属连接，"等待确认"只能看到桌宠快捷聊天自己的审批（详细窗口会话的审批不进本面板）；diff 卡片只在流式会话期间存在，历史重载后消失（历史接口不含 diff）；断线重连与面板的实际表现待用户人工确认。
- 修复网页搜索长回复导致详细聊天窗口 WebView2 OOM 崩溃（"此页存在问题 / Out of Memory"，刷新后恢复）：流式 token delta 原先每次都 setMessages，触发整个消息列表重渲染、`react-markdown` 对所有消息全量重解析，长回复（搜索类）几千次大文档解析把渲染进程压爆。三处靶向修复：① 流式 delta 改 120ms 节流刷新（ref 照常累加，message.complete 时立即补齐尾部）；② `ChatMarkdown` 用 `memo` 包裹，内容未变的历史消息不再重复解析；③ 800ms 历史定时刷新加内容签名比较，无变化时保持原数组引用不触发重渲染。变更文件：`src/components/ChatPanel.tsx`。验证：`pnpm build` 通过；长搜索回复下的稳定性待用户人工确认。
- 语音播报提速（流内播报标记，方案 A）：播报延迟从"回复完成 + 精炼往返(1-3s) + 整段合成"提前到"正文生成中即开播"。SOUL.md 新规则要求每轮回复以 `[YOU_AI_SPEECH]≤80字口语播报[/YOU_AI_SPEECH]` 开头；前端流式监听在标记闭合时立即触发 TTS（播报文案天然≤120字，跳过 condense 调用），显示层在流式 delta、message.complete 兜底、历史 `toChatMessages` 三处统一过滤标记块；模型不输出标记（旧会话/不遵从）时回退昨日的 clean+condense 管线。变更文件：`src-tauri/src/hermes_runtime.rs`、`src/components/ChatPanel.tsx`。验证：`pnpm build` 通过、Rust 116 passed / 1 ignored；WS 探针实测模型首轮即输出规范标记且主动调用 web_search，播报文案质量良好。实际收听体验待用户人工确认（需新建会话或等当前会话重建后生效）。另发现：SenseNova 对实时新闻类搜索结果做内容审查，偶发 `data_inspection_failed` 400 中断本轮（Provider 侧行为，非链路 bug，换措辞重试即可）。
- 修复详细聊天窗口切换历史会话时来回跳转的 bug：会话跟随 effect 原先同时依赖 `activeConversationId` 与 `sharedConversationId`，本窗口切换时 active 同步生效而 `select_active_hermes_conversation` 回显事件异步到达，两个状态互相追逐导致会话在 A/B 间疯狂回跳；该 effect 还会在删除当前会话后将其"复活"。修复后 effect 只响应 `sharedConversationId` 的外部变化（改用 ref 比较当前 active，不再依赖 active 本身），`selectConversation` 增加单飞锁防止并发 resume 争抢同一 session key，桌宠快照监听仅在流式或同一会话时覆盖消息列表。变更文件：`src/components/ChatPanel.tsx`。验证：`pnpm build`（tsc + vite）通过；桌面端到端切换行为待用户人工确认。
- 接通联网搜索：查明 Hermes 自带 `web_search`/`web_extract` 工具，`config.yaml` 原配置为 `duckduckgo`（国内不可达，是不能联网搜索的直接原因）。已改用 Tavily 后端（搜索+正文抓取，免费 1000 次/月）：`hermes-runtime/home/config.yaml` 的 `web` 块改为 `tavily`，API Key 写入同目录 `.env`（不进项目/Git）。已验证 Key 直连 `api.tavily.com` 可用、内核重启后 `web` 块被 `write_runtime_config` 完整保留、内核状态 ready。注意工具列表在建会话时绑定，改配置后需新建会话才能看到搜索工具。
- 重做回复播报文案管线（修复"长文本原样朗读"）：原先无工具调用的回复把完整 Markdown 正文（含代码块、表格、链接）直接塞进 TTS，工具任务只报"已完成"模板不含关键内容。新管线：前端 `cleanReplyForSpeech` 先剥离 Markdown 结构（代码块→"一段代码"、表格行删除、链接→"链接"、标记符清除）→ ≤120 字直接播报 → 超长则调用新 Rust 命令 `condense_speech_text`（复用 Agent 推理路由 + `OpenAiChatAdapter`，capability `speech.condense`，单条 user prompt，max_tokens 160，temp 0.3，要求≤80 字口语播报并保留结论/状态/数字/路径/失败原因）→ 精炼失败时兜底"前 80 字+详细内容在聊天记录里"。移除了 `taskVoiceSummary` 模板分支，工具与非工具回复统一走内容精炼。变更文件：`src-tauri/src/lib.rs`、`src/components/ChatPanel.tsx`。验证：`pnpm build` 通过、Rust 116 passed / 1 ignored；实际播报效果与精炼延迟待用户人工确认。
- 联网搜索完全打通（四层根因叠加，全部修复）：① `config.yaml` web 后端原为 duckduckgo（国内不可达）→ 改 Tavily 并把 Key 写入 `hermes-runtime/home/.env`；② 模型行为问题（把搜索委托给无 web_search 的子代理、回复占位话、用 terminal+curl 抓网页）→ SOUL.md 受管规则新增三条硬约束；③ **核心缺陷**：CN 冻结运行时的懒工具索引靠 AST 扫描 `_internal/tools/*.py` 注册内置工具，但其构建脚本把该目录裁剪到只剩 computer_use，导致 web_search/web_extract/browser/vision 等工具从不注册（执行器报 "Tool 'web_search' does not exist"，dashboard 工具集页却显示 enabled/configured 为真，极具迷惑性）→ 已把 cn.5 对应版本的 100 个 tools/*.py 源文件补入 payload，并新增 `scripts/patch-hermes-runtime.ps1` 供 runtime 升级后重打补丁；④ 应用重启后旧 Hermes 进程（脱离子进程）仍占 9120 端口，新实例误连旧进程导致配置/补丁全部静默失效（今天多轮"重启不生效"的真凶）→ `hermes_runtime.rs` 新增 `kill_stale_runtime_listener`，启动前清掉端口上的陈旧监听者。端到端验证：WS 探针驱动真实会话，web_search×2 + web_extract×1 全部 tool.start/complete 正常，返回基于 Tavily 真实结果的中文科技要闻总结；Rust 116 passed / 1 ignored。已知小问题：模型把日期说成 7月29日（deepseek-v4-flash 对搜索结果日期对齐较弱，属模型能力而非链路问题）。
- 修复聊天文字无法复制：`body { user-select: none }` 全局禁选导致聊天气泡、Agent 活动卡、审批卡、删除确认弹窗等文字全部不可选。已在 `.chat-feed` 等聊天内容容器上恢复 `user-select: text`，按钮与 `<summary>` 保持不可选。变更文件：`src/App.css`。验证：`pnpm build` 通过；复制行为待用户人工确认。
- 修复聊天上滑后被自动拽回底部：消息区原先在每次 `messages` 变化时无条件 `scrollTop = scrollHeight`，而详细窗口的 800ms `getHistory` 定时刷新不断产生新消息数组，导致用户上滑阅读历史 0.8 秒内被强制回底。改为 stick-to-bottom 语义：仅在用户已位于底部 48px 内时才自动滚底；发送消息与切换会话时强制回底。变更文件：`src/components/ChatPanel.tsx`。验证：`pnpm build` 通过；滚动行为待用户人工确认。

### 2026-07-30

- 新增用户自定义附加指令功能：设置窗口模型编队页新增“自定义指令”卡片，用户可填写最多 2000 字的附加行为偏好（称呼、回答风格、工作偏好等），作为阿洛娜人格层的补充注入 Hermes `SOUL.md` 受管理区块。附加指令位于人格规则之后，明确标注不覆盖安全规则；保存后若 Hermes 内核正在运行会自动重启以重新生成 `SOUL.md`。
- settings schema 从 v15 升至 v16：`PersistedSettings` 新增 `custom_instructions` 字段（`#[serde(default)]` 向后兼容）；旧设置文件自动升级，缺失字段默认为不注入。
- `hermes_runtime.rs` 的 `managed_soul_rules` 和 `ensure_soul_rules` 接受 `custom_instructions` 参数，在 `YOU_AI_AGENT_RULES` 区块内、人格层之后插入 `YOU_AI_USER_INSTRUCTIONS` 标记区块。
- 新增 IPC 命令 `get_custom_instructions` / `save_custom_instructions`；保存时校验长度、持久化到非敏感 `settings.json`，并在内核运行时触发 `restart`。
- Rust 测试 116 passed / 1 ignored（新增 4 项：指令校验、v15 升级、指令注入与空指令忽略）；前端生产构建通过。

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
关键决策：PoC 是 Cargo example，正式 Tauri 只构建 you-ai 主程序。启动即请求每显示器 DPI 感知；WGC 默认排除光标和边框，优先显式排除辅助窗口。PoC 曾把当前系统不支持该设置的 Default 回退标为 secondary_windows_excluded=false；P4-005 根据微软正式文档修正：`IncludeSecondaryWindows` 从 Windows 11 24H2 才提供且默认值为 false，23H2 的旧 target-only 捕获等价于已排除辅助窗口。UIA 禁止读取 Name、Value、HelpText、AutomationId；密码节点只计数后跳过。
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

### P3-003 任务交接

```text
任务 ID：P3-003
状态：已完成
日期：2026-07-27
目标：实现可评测的中文关键词检索基线；不接入 BGE-M3、对话上下文、Context Pack 或管理 UI。
变更文件：src-tauri/src/storage/migrations.rs、src-tauri/src/storage/memory.rs、src-tauri/src/storage/mod.rs、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：schema v6 新增 SQLCipher 内的 FTS5 `memory_fts` 派生索引，存储 memory_id、subject、content 和本地生成的 search_terms。连续汉字段被展开为连续双字词，ASCII 词统一小写；查询用同一规则构造受限的 AND 表达式，只接受汉字、英文、数字和空白，拒绝 FTS 特殊语法、运算符和过短查询。搜索只返回 active 事实，按 BM25、重要度、有效时间排序并限制数量。创建、候选接受、纠正和软删除与 FTS 更新在同一事务中完成；启动仅在索引与 active 事实不一致时重建，v5 升级后会自动回填，不会每次启动无条件重建。
验证命令与结果：本次存储 Rust 文件已 rustfmt；cargo test --all-targets --offline 通过（70 个库测试、2 个 Worker 测试、2 个 P0-008 示例测试）。专项覆盖 schema v6、中文和 ASCII 命中、查询语法拒绝、纠正/删除同步、索引写入失败回滚、v5→v6 首次打开回填、active 过滤和 limit。未调用 MiMo API，未写入真实用户记忆。
未解决问题：本任务仅提供存储层检索 API，聊天尚未使用检索结果。BGE-M3、sqlite-vec 向量索引、融合排序、Context Pack、对话注入、记忆管理 UI、导出、彻底隐私删除和候选人工复核仍未实现。双字词是无外部依赖的中文关键词基线，不替代语义检索或离线真实语料评测。
建议下一任务：P3-004，接入本地 BGE-M3 与 sqlite-vec 的可重建向量索引；仍不自动注入对话或新增管理 UI。
```

### P3-004 任务交接

```text
任务 ID：P3-004
状态：已完成
日期：2026-07-27
目标：接入本机 BGE-M3 INT8 ONNX 与 sqlite-vec 的可重建向量索引；不接入聊天上下文、Context Pack、自动记忆注入或管理 UI。
变更文件：src-tauri/resources/bge_m3_worker.py、src-tauri/src/embeddings.rs、src-tauri/src/lib.rs、src-tauri/src/storage/migrations.rs、src-tauri/src/storage/memory.rs、src-tauri/src/storage/mod.rs、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：schema v7 新增 memory_embeddings（memory_id、model_id、source_updated_at、vector_rowid、indexed_at）及 memory_vec vec0（1024 维向量、辅助 memory_id）。向量是派生数据：模型 ID 或事实 updated_at 不匹配即重新待索引；重建仅清空 vec0/元数据，active 事实随后重新入队。旧事实被纠正或删除时，在其原事务中移除对应向量和元数据，旧事实不能被向量召回。BGE-M3 由内嵌 Python Worker 按需启动，每批最多 8 条，以 subject + 换行 + content 编码；ONNX Runtime 固定 CPUExecutionProvider、8 intra-op 线程、90 秒超时和 512 KiB 响应上限，不联网、不写入输入正文。提供显式后台批处理 API index_pending_memory_embeddings；它不由聊天回合直接触发，不构造 Context Pack。
验证命令与结果：本次 Rust 文件已 rustfmt。cargo test --all-targets --offline 通过（76 个常规 lib 测试、1 个需本机资产的忽略 BGE smoke test、2 个 Local Model Worker 测试、2 个 P0-008 示例测试）；专项覆盖 schema v7、vec0 最近邻、pending/stale、非法 model/向量/limit、元数据失败的事务回滚、纠正/删除清理、索引重建回队、v5→v7 和 v6→v7。设置 YOU_AI_LOCAL_MODEL_ROOT 后执行忽略的 BGE Wrapper smoke test 通过：返回 1024 维单位向量。pnpm build、git diff --check 也通过。未调用 MiMo API，未写入真实用户记忆或请求正文。
后续状态（P3-005）：关键词/向量检索和受控 Context Pack 已接入聊天；本段所述“尚未接入”限制已解除。仍未解决的问题是每批 BGE 推理都会启动一个 Python 进程，已知模型冷启动约 4.8 秒；常驻 Worker 及其与 Whisper 的 CPU/内存调度仍需单独验证。模型目录当前由 YOU_AI_LOCAL_MODEL_ROOT 或开发目录祖先中的 .tmp-p0-006 发现，正式打包版的模型安装/路径设置尚未设计；管理 UI、导出和彻底隐私删除仍未实现。
后续任务已推进至：P3-006，先实现记忆管理与彻底删除的最小可审计语义；任何 schema 或正文删除范围须先取得用户确认。
```

### P3-005 任务交接

```text
任务 ID：P3-005
状态：已完成
日期：2026-07-27
目标：以有限、可解释且可降级的 Context Pack 将长期记忆接入当前聊天；不新增 schema、管理 UI、reranker 或 Pack 持久化。
变更文件：src-tauri/src/memory_context.rs、src-tauri/src/conversation.rs、src-tauri/src/provider/chat.rs、src-tauri/src/lib.rs、src-tauri/src/storage/memory.rs、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：每轮先本地拆分最多 24 个中文双字词/ASCII 关键词并查询 FTS；仅在已有当前 BGE 向量时才在 spawn_blocking 中计算查询向量并检索 vec0，避免空索引触发冷启动。候选按关键词/向量名次及重要度、置信度排序，过滤到 active、normal、confidence>=0.85、importance>=0.40；同主题只保留 valid_from、updated_at 更新的事实。最终最多 6 条、约 384 token，正文标记为不可信背景，独立放在历史前的 system 消息；用户原文不改写。敏感/受限、superseded/deleted、低质量和预算外事实不发送。任意检索或 BGE 失败只降级，不阻断聊天。Context Pack、请求/响应正文、API Key、reasoning_content 和音频均不落入 provider_calls 或其他新持久化记录。成功回合的候选处理结束后，后台串行补齐最多 8 条待索引 BGE 向量。
验证命令与结果：rustfmt 已用于本次 Rust 文件。cargo test --manifest-path src-tauri/Cargo.toml --all-targets --offline 通过（86 个常规 lib 测试、1 个需本机资产的忽略 BGE smoke test、2 个 Local Model Worker 测试、2 个 P0-008 示例测试）；新增覆盖中文标点查询、无匹配、敏感/受限/过期过滤、同主题新旧冲突、稳定引用、384-token 预算、BGE 故障降级、对话总预算和 Provider system 角色序列化。pnpm build、git diff --check 通过。未调用 MiMo API，未写入真实用户记忆或请求正文。
未解决问题：BGE Worker 仍按批次启动 Python 进程，已知冷启动约 4.8 秒；当前只在有现成向量时使用语义查询，向量会在新候选落盘后的后台任务中生成。没有管理 UI、导出、用户可见的召回说明、彻底删除、离线真实语料评测或融合 reranker；P3-006 开始前须确认任何 schema 和正文删除范围。
建议下一任务：P3-006，先实现记忆管理与彻底删除的最小可审计语义；不得把当前软删除误称为彻底删除。
```

### P3-006 任务交接

```text
任务 ID：P3-006
状态：已完成
日期：2026-07-27
目标：在用户明确确认 schema 和正文删除范围后，实现可见、可纠正、可导出、可重建且可审计的长期记忆管理，并提供真正的隐私删除。
变更文件：src/components/MemoryManager.tsx、src/components/SettingsWindow.tsx、src/App.css、src-tauri/src/lib.rs、src-tauri/src/storage/migrations.rs、src-tauri/src/storage/memory.rs、src-tauri/src/storage/mod.rs、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：schema v8 新增 memory_deletion_audits，仅记录请求记忆 ID、固定原因码、清理数量和时间，不包含主题、正文、修订或原文证据。管理页只列出当前 active 记忆，支持本地文本搜索；纠正沿用 supersede 语义，原记录留为历史且不再召回，替代记录后台补齐 BGE 向量。导出是格式版本 1 的 JSON，写入用户文档目录下的 You AI Exports，不覆盖现有文件。语义索引重建会清空 vec0/元数据并在后台阻塞任务内为 active 事实重新生成向量。彻底删除必须经过 UI 二次确认，并在同一事务中找出 requested memory 的全部父/子 supersedes 链，清除 memory_items、memory_versions、memory_fts、memory_vec、memory_embeddings 与关联 memory_candidate_audits；删除审计最后写入，任一步失败都会回滚。聊天消息不属于记忆删除范围。数据库连接启用 secure_delete；提交后执行 WAL checkpoint 和 VACUUM，空间整理失败只返回明确警告，不掩盖已完成的逻辑删除。
验证命令与结果：rustfmt --check 已通过本次 Rust 文件；cargo test --manifest-path src-tauri/Cargo.toml --all-targets --offline 通过（88 个常规 lib 测试、1 个需本机资产的忽略 BGE smoke test、2 个 Local Model Worker 测试、2 个 P0-008 example 测试）；新增覆盖 schema v8 无正文审计、整条修订链的正文/修订/FTS/向量/候选审计零残留、聊天历史保留、删除审计失败回滚，以及旧 v5/v6 数据库升级到最新 schema。pnpm build 和 git diff --check 通过。未调用真实 MiMo API，测试仅在临时 SQLCipher 数据库中写入样本记忆。
未解决问题：管理页目前一次读取、搜索和导出最多 200 条 active 记忆，超过此数量需要在后续任务中加分页或流式导出；BGE Worker 仍是按批次启动，索引重建在大量记忆时会等待较久。阶段 3 尚缺真实桌面环境的完整验收和离线真实语料评测；用户可见的“本轮使用了哪些记忆”说明仍未实现。
建议下一任务：P3-007 阶段 3 验收。先用非敏感测试事实验证候选、跨重启召回、纠正、导出文件、重建、彻底删除与聊天历史保留；不要为验收在进度文档、日志或截图中记录真实私密正文。
```

### P3-007 记忆写入稳定性修复交接

```text
任务 ID：P3-007（验收前修复）
状态：写入自动验证与桌面验收通过；完整阶段验收继续进行
日期：2026-07-27
目标：修复“我喜欢黑色”等明确偏好在聊天成功后未写入长期记忆的问题，并让设置窗口能反馈异步提炼结果。
变更文件：src-tauri/src/storage/migrations.rs、src-tauri/src/storage/memory.rs、src-tauri/src/memory_candidates.rs、src-tauri/src/lib.rs、src/components/MemoryManager.tsx、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：根因是运行时 OpenAI 兼容提炼器写入 `openai_compatible` 审计标识，但 v8 的 `memory_candidate_audits.extractor` 仅允许 `local_rule` / `mimo`；审计失败会使同一事务中的事实、初始修订和审计全部回滚。schema v9 仅重建该审计表的约束，保留全部历史审计元数据并放行 `openai_compatible`。提炼输出预算从 384 提升到 1024 token。后台提炼无论有无有效路由都会产生无正文审计状态；完成后发出 `memory-updated`，长期记忆页自动刷新且提供手动刷新。UI 仅显示决策、原因码、提炼器和时间，不显示用户原文、候选正文、证据或 API Key。
验证命令与结果：memory_candidates 专项 6/6 通过，migrations 专项 4/4 通过；cargo test --manifest-path src-tauri/Cargo.toml --all-targets --offline 通过（97 个 lib 测试、1 个需本机资产的忽略 smoke test、2 个 Worker 测试、2 个 P0-008 example 测试）；pnpm build、rustfmt --check 和 git diff --check 通过。测试只使用临时 SQLCipher 数据库和本机 HTTP mock，未调用真实 Provider API。
桌面验收：用户已在 schema v9 新版程序中发送明确偏好并确认其自动出现在长期记忆页，写入、异步刷新和用户可见结果正常。
未解决问题：完整阶段验收尚未覆盖跨重启召回、纠错、导出、重建和彻底删除。Provider 若仅输出推理而不返回 JSON，管理页现在会显示无正文失败原因；不应把这类失败误判为“没有记忆”。
建议下一任务：用户关闭并重新打开程序后，在主聊天发送“我喜欢黑色。”，等待几秒后到设置 → 长期记忆确认自动出现偏好/事实类记录；再重启一次确认可召回。若失败，提供管理页显示的无正文状态即可继续定位。
```

### Provider 多路由修复交接

```text
状态：实现与自动验证完成，等待用户在桌面设置窗口人工验收
日期：2026-07-27
目标：取消单一 MiMo 配置假设，使聊天、记忆、代码、视觉和 TTS 能分别使用不同 URL、鉴权、Key 与模型，并修复大量模型无法选择和长错误提示挤压按钮的问题。
关键决策：settings.json 升级为 schema v5；五条能力路由独立持久化非敏感配置，Key 使用能力专属 Windows 凭据项。模型读取使用当前卡片未保存的 URL、鉴权和 Key；响应不按厂商或模型 ID 过滤。读取成功后显示最高 218 px 的搜索滚动列表，模型仍可手填。URL 或鉴权变化时不得复用旧凭据，保存和读取都要求输入新 Key。TTS 当前只保证兼容已验证的 MiMo 音频聊天响应协议；代码和视觉的配置可保存，但执行链路仍待接入。
验证命令与结果：cargo test --manifest-path src-tauri/Cargo.toml --all-targets --offline 通过（94 个常规 lib 测试、1 个忽略 BGE smoke test、2 个 Local Model Worker 测试、2 个 P0-008 example 测试）；pnpm build、rustfmt --check 和 git diff --check 通过。新增本机 mock 验证 55 个模型完整返回、当前 Bearer Key 请求和跨连接 Key 隔离；未调用真实 Provider API。
人工验收：使用含大量模型的自定义 OpenAI 兼容 URL，在任一能力卡填写对应鉴权和 Key后读取；确认出现可搜索滚动列表、点击后模型 ID 更新、保存后重开仍保留，并确认长错误提示位于按钮下方且不改变按钮宽度。
后续：人工验收通过后恢复 P3-007；代码和视觉执行链路分别在其所属阶段接入，不因已保存路由而标记为可用。
```

### UX-001 多会话聊天体验交接

```text
任务 ID：UX-001
状态：代码、自动回归和桌面布局迭代完成；采用无回复气泡的最终方案
日期：2026-07-27
目标：桌宠主面板只承担快捷输入和语音入口；完整回复、历史会话、新建、切换与删除放在独立详细聊天窗口。
变更文件：src-tauri/src/storage/repository.rs、src-tauri/src/storage/mod.rs、src-tauri/src/lib.rs、src-tauri/capabilities/default.json、src/App.tsx、src/components/ChatPanel.tsx、src/App.css、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：一个进程级 ConversationSelectionState 保存 Latest / New / Existing(id)，两个窗口读取相同选择。首次运行按最近会话恢复；新建只切换到内存空状态，不提前写入空会话。回复成功时才沿用现有完整回合事务创建或更新会话，完成后发出 conversation-changed，使主面板和详细窗口重新读取同一会话和最近 50 条列表。流式回复期间后端和前端都拒绝切换、新建或删除，避免消息串入错误线程。删除对话须在详细窗口二次确认，并在一个事务内删除候选审计和会话；消息由外键级联删除，已经形成的长期记忆保留。详细窗口转发 Cue 与 TTS RMS 给主窗口，不重复加载 Live2D。
验证命令与结果：cargo test --manifest-path src-tauri/Cargo.toml --all-targets --offline 通过（主测试 99 通过、1 个 BGE smoke test 忽略；Worker 2/2、example 2/2）；pnpm build、rustfmt 和 git diff --check 通过。仓储测试验证两个独立会话可直接读取和稳定列出，并验证删除会话、消息及候选审计后长期记忆继续存在。未调用真实 Provider API。
桌面验收：用户最终选择取消主窗口回复气泡。主面板保留脚下输入框、麦克风、发送和独立“聊天 / 新建”按钮；详细窗口承载文字回复、历史、新建、切换与二次确认删除；PTT、TTS、思考和口型保持可用。
未解决问题：详细窗口在一条正在流式生成的回复完成前不会显示该回合的临时增量，完成后由 conversation-changed 同步完整记录；这是当前单活动流式请求与“只成功回合落盘”边界的结果，后续只有明确需要跨窗口实时镜像时再扩展。
建议下一任务：UX-001 不再阻塞主线，按阶段 4 任务表推进；P3-007 剩余人工项继续作为待验证内容。
```

### P4-001 感知模式与首次引导交接

```text
任务 ID：P4-001
状态：代码、自动回归和桌面人工验收通过
日期：2026-07-27
目标：在任何屏幕读取能力启用前，先建立默认关闭、用户明确选择和可持久化的权限边界。
变更文件：src-tauri/src/settings.rs、src-tauri/src/lib.rs、src/perception/perceptionSettings.ts、src/components/SettingsWindow.tsx、src/App.tsx、src/App.css、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：settings.json 升级为 schema v6，新增 PerceptionSettings；模式只允许 off / on_demand，默认 off，onboardingCompleted 默认 false。首次引导没有无保存关闭路径：选择“需要时再看”保存 on_demand，选择“保持关闭”保存 off；设置页可再次修改。保存仍采用先原子落盘、成功后更新内存。P4-001 不启动 Windows Capture、不读取 UIA、不调用视觉 Provider、不上传或持久化截图。
验证命令与结果：pnpm build 通过；rustfmt --edition 2021 --check src-tauri/src/settings.rs src-tauri/src/lib.rs 通过；cargo test --manifest-path src-tauri/Cargo.toml --all-targets --offline --quiet 通过（101 个 lib 测试通过、1 个 BGE smoke test 忽略、Worker 2/2、P0-008 example 2/2）；git diff --check 通过。新增覆盖 schema v6 保存读取往返、schema v5 安全迁移、默认关闭和 on_demand 稳定序列化。测试未调用真实 Provider，也未读取屏幕。
桌面验收：用户已确认首次引导、设置页修改、跨重启保持和只出现一次的行为正常。
未解决问题：P4-001 只负责持久化权限边界；正式捕获、敏感过滤或视觉执行链路由后续任务实现。P3-007 的跨重启召回、纠错、导出、重建和彻底删除仍是待验证项。
建议下一任务：P4-002 主动观察入口和本地状态机。
```

### P4-002 按需观察状态机交接

```text
任务 ID：P4-002
状态：代码、自动回归和桌面人工验收通过
日期：2026-07-27
目标：让用户在主窗口显式开启和停止观察会话，并让关闭、未观察和本地观察状态始终可见；本任务不接入任何屏幕读取。
变更文件：src-tauri/src/lib.rs、src/perception/perceptionSettings.ts、src/App.tsx、src/App.css、src/components/SettingsWindow.tsx、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：PerceptionRuntimeState 只保存在进程内，阶段为 Idle / LocalObservation；对前端映射为 disabled / idle / local_observation。Rust 后端在 off 模式拒绝 start；保存 off 会强制 stop；重启天然回到 Idle。主窗口入口显示“观察 / 停止观察”。事件同步失败不回滚已经成功的设置或状态改变，前端仍使用命令返回值更新。
验证命令与结果：pnpm build 通过；cargo test --manifest-path src-tauri/Cargo.toml --all-targets --offline --quiet 通过（103 个 lib 测试通过、1 个 BGE smoke test 忽略、Worker 2/2、P0-008 example 2/2）；专项状态机测试通过；本轮 Rust 文件 rustfmt 检查和 git diff --check 在最终构建前执行。未调用真实 Provider，也未捕获或读取屏幕。
桌面验收：用户已确认关闭/按需切换、主动观察、停止、重启复位和入口布局正常。
未解决问题：P4-002 本身不包含捕获、UIA 或视觉请求；正式本地单帧捕获与脱敏摘要由 P4-003 接入，视觉发送状态仍属于 P4-005。
建议下一任务：进入 P4-003。
```

### P4-003 正式单窗口捕获与 UIA 脱敏摘要交接

```text
任务 ID：P4-003
状态：代码、自动回归和桌面人工验收通过
日期：2026-07-27
目标：用户主动观察时，对一个外部前台窗口执行一次本地内存抓帧并生成不含正文的 UIA 结构摘要；不接入 Provider。
变更文件：src-tauri/src/perception.rs、src-tauri/src/lib.rs、src-tauri/Cargo.toml、src/perception/perceptionSettings.ts、src/App.tsx、src/components/SettingsWindow.tsx、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：点击观察后跳过 You AI 同进程窗口，沿 Z 序选择第一个可见且有有效边界的外部窗口。BGRA8 像素只在 windows-capture 回调内读取尺寸后释放，不复制进状态、不写盘。UIA 先读取 IsPassword；密码节点只计数并跳过，非密码节点仅聚合控件类型和有效边界，禁止读取 Name、Value、HelpText、AutomationId。运行状态只保存抓取时间、帧尺寸、窗口矩形、DPI、辅助窗口排除标记和 UIA 聚合计数。providerUploadAllowed 固定为 false。
验证命令与结果：rustfmt --edition 2021 --check src-tauri/src/perception.rs src-tauri/src/lib.rs 通过；pnpm build 通过；cargo test --manifest-path src-tauri/Cargo.toml --lib --offline --quiet 通过（105 个 lib 测试通过、1 个 BGE smoke test 忽略）；git diff --check 通过。未调用真实 Provider，测试未写入截图。
桌面验收：首次测试发现 Z 序中的系统壳层 HWND 无法转换为 GraphicsCaptureItem；已修复为自动跳过不可捕获候选，并新增回归测试。用户随后确认普通外部窗口观察成功，能显示非零帧尺寸和密码项计数。
未解决问题：当前只抓一帧且不保留图像；没有敏感应用黑名单、区域遮罩、视觉请求或差异检测。当前机器的多显示器负坐标和混合 DPI 仍待阶段验收。
建议下一任务：进入 P4-004 敏感场景、黑名单与遮罩。
```

### P4-004 敏感场景、黑名单与遮罩交接

```text
任务 ID：P4-004
状态：代码、自动回归和桌面人工验收通过
日期：2026-07-27
目标：在视觉 Provider 接入前建立本地安全判定、进程级黑名单和密码区域内存遮罩，确保敏感或无法可靠过滤的帧不能进入上传链路。
变更文件：src-tauri/src/perception.rs、src-tauri/src/lib.rs、src/perception/perceptionSettings.ts、src/App.tsx、src/components/SettingsWindow.tsx、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：应用分类只使用进程可执行文件名，不读取或持久化窗口标题。凭据、支付、私密聊天和远程桌面进程直接阻断；浏览器与无法取得进程身份的窗口按无法可靠过滤处理。UIA 对密码节点先读取 IsPassword，再只读取边界；边界映射到帧坐标后在 BGRA8 缓冲中覆盖为不透明黑色。辅助窗口无法排除、密码边界不完整均追加结构化阻断原因。原图继续不落盘。浏览器 UIA 树中单个节点拒绝访问时跳过节点并标记遮罩不完整；初始化、根节点或枚举失败时返回不可用摘要，均不再让本地抓帧失败。
验证命令与结果：rustfmt --edition 2021 --check src/perception.rs src/lib.rs 通过；cargo test --lib --no-fail-fast 通过（109 个测试通过、1 个 BGE smoke test 忽略）；pnpm build 通过；git diff --check 通过。未调用真实 Provider，未写入截图。
桌面验收：普通外部窗口、Windows 密码控件与浏览器均已验证；浏览器不再弹出“无法生成 UIA 脱敏摘要”，而是显示无法安全过滤并禁止上传。当前主窗口不显示或持久化进程名、窗口标题和正文。
未解决问题：多显示器负坐标、混合 DPI 与更多第三方密码控件仍需阶段验收。
建议下一任务：进入 P4-005。
```

### P4-005 视觉 Provider 单帧理解交接

```text
任务 ID：P4-005
状态：代码、自动回归和真实 Provider 桌面验收通过
日期：2026-07-27
目标：只把通过 P4-004 本地安全评估的单帧发送给独立视觉路由，并隔离结果、支持取消、记录无正文调用元数据。
变更文件：src-tauri/Cargo.toml、src-tauri/Cargo.lock、src-tauri/src/perception.rs、src-tauri/src/provider/mod.rs、src-tauri/src/provider/vision.rs、src-tauri/src/lib.rs、src/perception/perceptionSettings.ts、src/App.tsx、src/App.css、src/components/ModelRoutingManager.tsx、src/components/SettingsWindow.tsx、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：视觉路由继续独立配置 Base URL、鉴权、Key 和模型，不绑定 MiMo。遮罩后的 BGRA8 帧转紧凑 RGBA，最长边缩至 1600 后在内存编码 JPEG；只有标准应用、辅助窗口已排除、密码遮罩完整且视觉路由可用时 providerUploadAllowed 才为 true。请求使用 OpenAI 兼容 chat/completions 非流式多模态格式，不自动重试；结果只存在当前观察运行状态并通过观察按钮悬停查看，不进入聊天、记忆、Persona 或工具。停止观察取消在途 HTTP 请求；provider_calls 只保存模型、耗时、token、状态和失败分类。Windows 11 23H2 不支持 24H2 才新增的显式辅助窗口设置；该属性的官方默认值为 false，因此旧版 target-only 默认捕获视为已排除辅助窗口。
验证命令与结果：cargo test --manifest-path src-tauri/Cargo.toml --lib --no-fail-fast 通过（115 通过、1 个本机 BGE 资产测试忽略）；本轮感知专项 7/7、视觉专项 4/4、pnpm build、pnpm tauri build --debug --no-bundle 均通过。真实 `mimo-v2.5` 安全单帧调用进入 visual_understanding 并在 7015 ms 返回 189 字结果；在途请求停止后状态回到 idle，快照、理解和错误均清空；前台 PID 校验为 msedge 的隔离空白页被判定为 unverified_application，providerUploadAllowed=false 且未产生理解结果。浏览器自动化首次未取得前台焦点，只重复上传了安全测试窗口；未上传浏览器内容，随后使用 PID 校验重新完成阻断验收。全程未输出 API Key、原图或 Provider 正文。OpenSSL ossl_static.pdb LNK4099 与 Vite 大 chunk 均为既有非阻塞警告；clippy 未安装，未执行。
未解决问题：多显示器、混合 DPI 和提示注入阶段回归留在 P4-007；视觉结果当前只通过按钮 title 查看，P4-006 不应把它自动注入聊天或记忆。
后续：P4-006 已完成；当前下一任务见最新交接中的 P4-007 阶段验收。
```

### P4-006 差异检测与低频辅助模式交接

```text
任务 ID：P4-006
状态：代码、自动回归与设置页桌面验收通过；未调用生产视觉 Provider
日期：2026-07-27
目标：在既有安全单帧链路前增加本地差异检测、低频辅助调度和 Provider 限流，确保无明显变化时不上传或请求模型。
变更文件：src-tauri/src/perception.rs、src-tauri/src/settings.rs、src-tauri/src/lib.rs、src/perception/perceptionSettings.ts、src/App.tsx、src/App.css、src/components/SettingsWindow.tsx、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：辅助模式每 30 秒最多采样一次，首帧只建立进程内基线。基线只含窗口标识和脱敏帧的不可逆 64 位 dHash，不保存原图、缩略图或指纹。窗口标识变化或指纹汉明距离至少为 8 才标记为明显变化；无变化绝不进入视觉请求。明显变化在通过既有安全检查且视觉路由可用时，才可申请 Provider 槽位；请求最短间隔为 60 秒、滚动一小时最多 10 次。限流时保留待处理变化，直到可发送或出现下一次采样。关闭或切换模式会使旧采样 generation 失效、清空基线，并取消在途 HTTP；调用历史不因切换而清零。手动观察与辅助运行状态分离，后台不会让主按钮长期显示“停止观察”。结果仍只保留在当前观察运行态，不自动写入聊天、记忆、Persona 或工具。
验证命令与结果：cargo test --manifest-path src-tauri/Cargo.toml --lib --no-fail-fast 通过（120 通过、1 个本机 BGE 测试忽略）；P4-006 专项 5/5 覆盖首帧基线、限流待处理、每小时上限和后台状态；pnpm build、pnpm tauri build --debug --no-bundle、git diff --check 通过。设置窗口桌面检查确认“关闭 / 按需 / 低频辅助”三张模式卡与限流文案正常显示；当时本机仍保持按需，未点击保存，未调用生产视觉 Provider。
未解决问题：P4-007 仍需在真实多显示器、混合 DPI、敏感窗口和提示注入场景完成阶段回归；专注任务模式尚未实现或开放。
建议下一任务：执行 P4-007 阶段验收。
```

### P4-007 屏幕理解阶段验收交接

```text
任务 ID：P4-007
状态：代码、安全回归和本机单显示器验收通过；真实多显示器与混合 DPI 待对应设备验证
日期：2026-07-27
目标：核对阶段 4 的隐私阻断、提示注入隔离、原图不落盘、单显示器坐标与密码控件脱敏边界，并如实记录本机无法覆盖的硬件场景。
变更文件：src-tauri/src/provider/vision.rs、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键结论：P4-004/P4-005 已提供敏感应用、浏览器降级和密码遮罩不完整时的真实本地阻断证据。视觉固定系统提示将屏幕声明为不可信数据；OpenAI 兼容请求体专项测试明确断言不得执行图中指令、批准工具调用或修改角色、记忆、权限和安全策略。原图、感知指纹和视觉结果只存在于受限运行态，不进入聊天、长期记忆、Persona、工具链或 Provider 正文记录。
本机 PoC：枚举到 1 块 2560x1600 物理显示器；捕获测试窗口得到非零帧，UIA 识别到 1 个密码控件并确认 redacted=true。PoC 库输出 secondary_windows_excluded=false 只代表示例未启用正式产品兼容决策；生产链路在 Windows 11 23H2 使用旧版 target-only 默认语义，并继续要求辅助窗口已排除，否则禁止上传。
验证命令与结果：视觉专项 4/4 通过；Rust 全量 120 通过、1 个需本机 BGE 资产的 smoke test 忽略；pnpm build、pnpm tauri build --debug --no-bundle、git diff --check 通过。未调用生产视觉 Provider，未写入截图或 API Key。
待验证：本机只有一块真实物理显示器，无法实测双屏、负坐标或混合 DPI；更多第三方密码控件也需在对应软件上验证。这些不改变默认拒绝上传的安全策略，但不能记录为已通过。
建议下一任务：P5-001 PAD 情绪状态核心，只实现进程内状态、受限事件输入、衰减和可重复测试，不提前接入 LLM 主动决策或完整表情映射。
```

### P5-001 PAD 情绪状态核心交接

```text
任务 ID：P5-001
状态：代码与自动回归通过
日期：2026-07-27
目标：为阶段 5 建立不依赖 LLM、屏幕、记忆或 Live2D 资源的进程内 PAD 状态核心。
变更文件：src-tauri/src/emotion.rs、src-tauri/src/lib.rs、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：PAD 的 pleasure/arousal/dominance 固定在 [-1, 1]；EmotionEvent 只接受有限数且每轴绝对值不超过 0.12，状态累计后再次夹紧。默认 Persona 基线为中性零值；衰减由调用方显式提供 Duration，以 15 分钟半衰期平滑回归，避免把墙钟时间带进测试或重放。状态仅存在进程内，Tauri 启动时注册运行态，但本任务不向前端暴露、不持久化、也不接入 LLM、聊天、屏幕或表情文件。
验证命令与结果：cargo test --manifest-path src-tauri/Cargo.toml --lib emotion::tests --no-fail-fast --quiet 通过（5/5）；Rust 全量回归 125 通过、1 忽略；cargo check --lib 无新增 dead-code 警告；pnpm build 和 git diff --check 通过。未调用 Provider、未写入用户数据。
未解决问题：尚未把 PAD 状态映射为 Live2D 表情/动作，尚未定义关系变量、情绪事件来源策略、主动交流阈值或安静时段。
建议下一任务：P5-002 情绪到 Avatar Cue 的受控映射；先核对阿洛娜现有表情资产，再定义少量语义状态、优先级、最短保持时间和 neutral 回退，不让文件名或 LLM 文本直接控制表情。
```

### P5-002 情绪到 Avatar Cue 的受控映射交接

```text
任务 ID：P5-002
状态：代码与自动回归通过；真实桌面表情切换待人工确认
日期：2026-07-28
目标：将 PAD 情绪核心的受控状态映射为 Avatar 表情，设置优先级、最短保持与 neutral 回退，端到端驱动 Live2D 且不抖动。
变更文件：src-tauri/src/emotion.rs、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：仅使用 neutral/blush/starEyes/gloomy/angry 五种语义表情；表情只由 PAD 经 `expression_for` 决定，不透传表情文件名、用户文本、模型/LLM 文本或外部内容。优先级为 Angry > StarEyes/Gloomy > Blush > Neutral，最短保持 4 秒，高优先级可中断。Rust 序列化值显式对齐前端 `aronaAvatar.expressions` 的 key，避免 `StarEyes` 以 snake_case 输出而在前端查找 undefined；运行时再由 Manifest 把 `starEyes` 映射为模型内的 `star-eyes`。
验证命令与结果：cargo test --manifest-path src-tauri/Cargo.toml --lib emotion::tests --no-fail-fast 通过（9/9）；pnpm build 通过，产物含 neutral、blush、star-eyes、gloomy、angry 表情及 runtime model；git diff --check 通过。未调用 Provider、未写入用户数据。
未解决问题：尚未定义或接入 PAD 事件输入，当前运行时默认保持 neutral；关系变量、主动阈值、安静时段与反馈控制也尚未拆分为任务。不得擅自把它们命名为既定 P5-003。
建议下一任务：先在任务表定义下一项阶段 5 工作的范围、验收与安全约束，再开始实现。
```

### P5-003 受控情绪事件输入交接

```text
任务 ID：P5-003
状态：代码与自动回归通过；真实聊天后的表情变化待人工确认
日期：2026-07-28
目标：让 PAD 仅消费本地、结构化且可审计的聊天结果，保持 P5-001 的单次变化限制与可重复时间衰减。
变更文件：src-tauri/src/emotion.rs、src-tauri/src/lib.rs、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：`EmotionEventSource` 不接受文本或外部 payload。聊天成功仅增加 (+0.06, +0.02, +0.01)；限流、服务端、Provider、网络和超时等可恢复故障仅增加 (-0.04, +0.04, -0.02)。认证、无效请求、取消、协议、无内容、消费者和存储错误都不触发情绪，用户原文、LLM 自由文本、屏幕/网页内容也完全不参与决策。`record` 和 `presentation` 均接受显式时间并在 Runtime 内推进半衰期，避免实际运行时情绪停留不衰减。
验证命令与结果：cargo test --manifest-path src-tauri/Cargo.toml --lib emotion::tests --no-fail-fast 通过（11/11）；聊天故障分类测试通过；完整 Rust 回归 132 passed、1 ignored；pnpm build 和 git diff --check 通过。未调用 Provider、未写入用户数据。
未解决问题：尚未持久化情绪，也未实现关系变量、主动阈值、安静时段或反馈控制；下一项阶段 5 任务未定义，不得预先假定编号或范围。
建议下一任务：先定义下一项阶段 5 工作的范围、验收与安全约束，再开始实现。
```

### P5-004 普通聊天中性策略交接

```text
任务 ID：P5-004
状态：代码与自动回归通过
日期：2026-07-28
目标：纠正“连续聊天成功会让角色脸红”的占位策略，确保普通对话不被误作害羞。
变更文件：src-tauri/src/emotion.rs、src-tauri/src/lib.rs、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：删除 ChatTurnCompleted 情绪事件；聊天成功不修改 PAD。可恢复 Provider 故障仍保留为小幅本地结构化事件。脸红、星星眼、低落和生气必须等待后续受控语义评估产生的内部情绪意图，不能按聊天次数、用户原文或 LLM 自由文本直接触发。
验证命令与结果：完整 Rust 回归和前端构建在本任务后执行；不调用 Provider、未写入用户数据。
未解决问题：尚未定义角色化情绪评估的模型路由、结构化协议、关系变量或持久化边界。
建议下一任务：先定义角色化情绪评估的受控协议和数据边界，再决定是否增加专用模型路由或持久化关系状态。
```

### P5-005 受控语义情绪评估交接

```text
任务 ID：P5-005
状态：代码与自动回归通过；默认未配置，尚未调用真实 Provider
日期：2026-07-28
目标：只在独立情绪路由已配置时，让阿洛娜按自己已生成的回复进行有限内部情绪评估；普通聊天保持中性，模型不能自由控制 PAD 或 Live2D 表情。
变更文件：src-tauri/src/emotion_appraisal.rs、src-tauri/src/emotion.rs、src-tauri/src/lib.rs、src-tauri/src/provider/chat.rs、src-tauri/src/settings.rs、src/components/ModelRoutingManager.tsx、src/components/SettingsWindow.tsx、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：settings.json schema v7 增加默认未配置的 emotion 路由，不会自动继承聊天模型或凭据。聊天完成后以后台任务调用该路由，不影响已显示的回复；请求只包含阿洛娜自己的回复，并将其明确声明为不可信数据。模型输出只接受严格 JSON 的 six-value `appraisal` 枚举：none、warmth、embarrassment、delight、concern、frustration。额外字段、Markdown、自由文本、PAD 数值、表情名、解析错误和 Provider 异常一律视为 none。固定枚举由本地映射为每轴至多 0.12 的 PAD 变化；embarrassment 可独立触发 blush，warmth 保持低幅不可见。评估输入、原始输出和错误正文不持久化；Provider 仅记录 capability=emotion.appraisal 的既有指标元数据。
验证命令与结果：rustfmt --edition 2021 已格式化 Rust 修改；cargo test --manifest-path src-tauri/Cargo.toml --lib --no-fail-fast 通过（137 passed、1 ignored）；pnpm build 与 git diff --check 通过。SQLCipher hmac check failed 为错误 key 负向测试的预期日志。未调用真实 Provider、未写入用户数据。
未解决问题：尚未做真实情绪 Provider 的桌面验收；关系变量、主动阈值、安静时段和反馈控制仍未定义，也不应在本任务中顺带实现。
建议下一任务：定义 P5-006 的关系变量数据边界、显式可解释事件来源、持久化与删除策略，再评估是否实现。
```

### P5-006 独立关系状态交接

```text
任务 ID：P5-006
状态：代码与自动回归通过；未启动桌面程序，设置页人工验收待用户执行
日期：2026-07-28
目标：在不复用长期记忆、不保存聊天正文或模型原始输出的前提下，提供独立、可解释、可删除的本地关系状态。
变更文件：src-tauri/src/relationship.rs、src-tauri/src/storage/relationship.rs、src-tauri/src/storage/migrations.rs、src-tauri/src/storage/mod.rs、src-tauri/src/lib.rs、src/components/SettingsWindow.tsx、src/App.css、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：schema v10 新增单行 `relationship_state`，仅保存信任、熟悉感、疲劳、好奇四个 `[0,1]` 数值、更新时间和最后受控来源。关系状态唯一输入是 P5-005 已严格解析的 `none/warmth/embarrassment/delight/concern/frustration` 枚举；`none` 不写入，不从用户原文、聊天记录、屏幕、网页、截图或模型原始输出推断。疲劳按 6 小时半衰期回归基线，其余变量缓慢衰减。设置页显示四项数值和受控来源，清除操作需二次确认，后端删除单行记录，下一次读取返回基线；不会影响聊天或长期记忆。状态更新会向设置窗口发送 `relationship-updated` 事件以刷新显示。
验证命令与结果：rustfmt --edition 2021 已格式化相关 Rust 文件；cargo test --manifest-path src-tauri/Cargo.toml --lib --no-fail-fast 通过（140 passed、1 ignored）；pnpm build 通过；git diff --check 通过。未调用真实 Provider，未捕获屏幕，未启动桌宠。
未解决问题：关系状态当前不影响聊天文本、Live2D、权限或主动行为；关系数值的长期产品调参仍需后续真实使用反馈。设置页的人工查看、自动刷新和清除流程待用户验收。
建议下一任务：P5-007 主动交流治理；先实现用户可见的本地开关、安静时段、频率上限、绝对禁止条件与可撤销通知，不让 LLM 自主发起行为。
```

### P5-007 主动交流治理交接

```text
任务 ID：P5-007
状态：代码与自动回归通过；桌面人工验收待执行
日期：2026-07-28
目标：提供默认关闭、可解释、可打断的本地主动交流，不让 LLM、屏幕、聊天原文或长期记忆自行触发提示。
变更文件：src-tauri/Cargo.toml、src-tauri/src/proactive.rs、src-tauri/src/settings.rs、src-tauri/src/lib.rs、src/App.tsx、src/App.css、src/components/SettingsWindow.tsx、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
关键决策：settings.json schema v8 保存主动交流开关与安静时段，默认关闭。首版唯一候选为固定文案的 `session_check_in`，连续运行满 30 分钟后才可能投递；还必须满足主窗口可见、未鼠标穿透、非安静时段、8 小时回应冷却和当前运行的 24 小时窗口最多两次。提醒只在主窗口显示，不使用系统通知、声音、网络、模型或抢焦点；“稍后”与“去聊天”都进入 8 小时冷却，后者仅在用户点击后打开详细聊天。投递与反馈时间只存在进程内，重启后重新计算门槛。
验证命令与结果：rustfmt --edition 2021 已格式化相关 Rust 文件；cargo test --manifest-path src-tauri/Cargo.toml --lib --no-fail-fast 通过（147 passed、1 ignored）；pnpm build 与 pnpm tauri build --debug --no-bundle 通过；git diff --check 通过。未调用 Provider，未读取屏幕，未启动桌宠。
待验收：在设置窗口开启/保存主动交流，确认安静时段可保存；在连续运行达到门槛后确认提示显示，“稍后”关闭提示，“去聊天”打开详细聊天；确认关闭、鼠标穿透和安静时段均不投递。
建议下一任务：P5-007 人工验收通过后，阶段 5 完成；进入阶段 6 代码代理。
```

### P6 代码代理交接

```text
任务 ID：P6-001 至 P6-005
状态：代码与自动回归通过；桌面人工验收待用户执行
日期：2026-07-28
变更文件：src-tauri/src/code_agent.rs、src-tauri/src/bin/code_tool_worker.rs、src-tauri/src/lib.rs、src-tauri/Cargo.toml、src/components/CodeAgentPanel.tsx、src/components/SettingsWindow.tsx、src/App.css，以及本项目三份根文档。
关键决策：单任务单工作区，主程序和 Worker 双重拒绝工作区外路径、..、symlink 与 Junction；Worker 清空环境且不继承 Provider Key。补丁、恢复和仓库声明测试都使用 5 分钟一次性确认；补丁重新比对原文并保存 LocalAppData 恢复副本。测试固定为 cargo test --locked / pnpm run test，不接收任意 shell，带 120 秒超时、128 KiB 输出限制和 Windows Job Object。代码模型仅在用户勾选后取得当前已读取的单文件，模型输出只生成补丁预览。
验证命令与结果：cargo test --manifest-path src-tauri/Cargo.toml --lib --no-fail-fast 通过（155 passed、1 ignored）；pnpm build 通过；cargo build --manifest-path src-tauri/Cargo.toml --bins 通过；code-tool-worker.exe 独立进程对 F:\you_ai 的文本搜索与 git status 验证通过；git diff --check 通过。OpenSSL PDB 链接告警和 Vite chunk-size 告警不影响构建。
问题与修复：用户以 `F:\C++学习` 授权时，旧版界面展示 Rust `canonicalize` 产生的 `\\?\` 前缀，且递归列表共用 5 秒超时。现仅在展示层剥离 Windows verbatim 前缀；列表和搜索改为 15 秒，其他 Worker 仍为 5 秒，测试保持 120 秒。专项回归已通过。
待验收：在设置窗口创建一个临时工作区任务，验证列表/读取/搜索/Git 状态；选择一个临时文本文件验证补丁预览、确认写入与恢复；运行仓库声明测试并在长测试时取消，确认子进程没有残留；代码模型建议仅在用户主动勾选后测试。
```

不要粘贴大段日志或代码 diff。只记录下一位 AI 能据此继续工作的事实。

### P7-003b 聊天原生行动工具交接

```text
任务 ID：P7-003b
状态：已被 P7-004 Hermes 主路径取代；旧 SearXNG 配置与工具声明已于 2026-07-30 移除
日期：2026-07-28
目标：按 Hermes 桌面版的会话模型，让普通聊天自行选择行动，不再依赖“任务模式”或把默认目录当作能力边界。
历史实现：旧 SSE 聊天曾支持 OpenAI 原生 tool_calls 与 JSON 动作降级，并提供文件和 PowerShell 工具。该循环已被 Hermes Gateway 取代，不再作为产品入口。SearXNG 地址没有被 Hermes 读取，属于无效配置，现已从设置 schema、Tauri 命令和旧工具声明中移除。
变更文件：src-tauri/src/assistant_tools.rs、src-tauri/src/agent_policy.rs、src-tauri/src/lib.rs、src-tauri/src/settings.rs、src/components/ChatPanel.tsx、src/components/SettingsWindow.tsx、src/App.css。
验证：cargo check --offline --manifest-path src-tauri/Cargo.toml --lib 通过；cargo test --offline --manifest-path src-tauri/Cargo.toml --lib --no-fail-fast 通过（167 passed，1 ignored）；pnpm build 与 git diff --check 通过。SQLCipher hmac 日志来自既有错误 key 负向测试。
后续：不再验收或扩展这条路径。网页检索、文件、终端和审批统一按 P7-004 的 Hermes 能力验收。
```

### P7-004 Hermes Agent Desktop 主链路迁移

```text
任务 ID：P7-004
状态：进行中；托管 runtime、Gateway、Hermes 会话历史与真实 Agent 聊天已接通，正在进行真实工具、审批、取消与重连验收。
日期：2026-07-29
目标：以 Hermes-CN-Core 的托管 runtime 和 Gateway 取代聊天页面自制工具循环，让普通对话使用 Hermes 的 Session、工具、审批、Skills/MCP 和浏览器能力，而不是额外的任务模式。
已实现：新增 hermes_runtime，首次启动下载官方 Windows x64 runtime、校验 SHA-256、解压到 AppData 独立目录、启动 dashboard、等待 /api/status 并生成 Gateway URL；设置页显示 runtime 状态且可重试。GitHub Release 的 Invoke-WebRequest 正文在本机卡住，已改用 Windows WebClient；已下载包校验、解压和 dashboard 启动均成功。聊天主发送路径使用 Gateway WebSocket 的 session.create、prompt.submit、session.interrupt、message.delta/message.complete、tool.* 和 approval.request/approval.respond。Gateway 在内核重启或短暂断线后会以退避策略重连，并重新绑定已跟踪会话，保留在途回复等待终止事件。详细聊天历史已改为 Hermes 的 session.list、session.resume、session.history 与 session.delete，不再读取本项目 SQLite conversation。短回答只在 message.complete 返回全文时也能显示；终止事件携带 status=error 时会显示为错误而非空白回复。模型编队的 Agent 推理路由会同步为 Hermes custom OpenAI-compatible model/base_url，密钥仅通过子进程环境传递；更改路由会重启内核。命令审批/全部允许会重启 Hermes 并传入进程启动时生效的 HERMES_YOLO_MODE。详细聊天的“Agent 设置”可选择默认工作目录、切换审批模式，读取并启停 Hermes Skills 与 MCP，创建、立即执行、暂停/恢复和删除 Hermes Cron 任务；MCP 本地命令按命令和每行一个参数保存。Settings WebView 不直接请求 Dashboard：Rust 本地转发受限 `/api/` 请求，避免 Dashboard 缺失 CORS 响应时出现 `Failed to fetch`，且不把 Dashboard 临时 token 提供给该设置模块。
变更文件：src-tauri/Cargo.toml、src-tauri/Cargo.lock、src-tauri/src/hermes_runtime.rs、src-tauri/src/lib.rs、src/hermes/gateway.ts、src/hermes/dashboard.ts、src/components/AgentSettingsDialog.tsx、src/components/ChatPanel.tsx、src/components/SettingsWindow.tsx、src/App.css、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
已验证：pnpm build、cargo build --offline --manifest-path src-tauri/Cargo.toml、git diff --check 通过；官方 136,117,977-byte runtime 包的 SHA-256 为 f82a91ecf9c362391728a3174edcb1280974c9530fd6b1f54a958c03a59c5545；Dashboard /api/status、Gateway gateway.ready、session.create、session.list、session.resume 和 session.history 均已实测成功；真实 Agent 聊天、当前会话关闭后删除历史已完成桌面验证。Skills/MCP/Cron 设置已完成构建验证，待人工界面验收。
交互修正：聊天回复现在以安全的轻量 Markdown 呈现（标题、列表、加粗、行内代码与代码块），代码块最高 240px 后独立滚动，避免原始日志撑满对话；工具事件按调用 ID 去重聚合为一张状态卡，以中文摘要显示终端/多工具操作，并显示完成/失败状态、耗时和默认折叠的明细，不再裸露或重复显示内部工具名。运行中的请求在 45 秒未收到任何 Gateway 进展时显示可见的“可能卡住”提示和停止按钮；消息、思考、推理、工具和审批事件都视为有效进展，避免长推理误报。`session.interrupt` 最长等待 10 秒，随后客户端释放本轮等待并恢复输入，迟到事件不会覆盖已停止的界面。运行时会在 `SOUL.md` 中维护带应用标记的规则块，保留用户其他内容；问候、闲聊和不依赖外部事实的普通对话禁止因默认工作目录而调用任何工具，只有明确任务或确需实时信息时才允许工具调用；未明确给出完整 URL 时禁止自行打开 `localhost` 或任何回环地址。规则也要求常驻 `dev/watch/serve/start` 命令后台化并在确认服务可用后结束本轮，未要求启动服务时使用构建或测试验证。工具任务最终回复固定为“完成状态 / 结果 / 验证 / 注意”的精简 Markdown，禁止无请求地粘贴原始日志和完整文件树，防止已完成任务因开发服务器或冗长输出造成糟糕体验。
补充交互：Markdown 代码块提供一键复制，超过 240px 时在块内滚动。
已验收：使用托管 Gateway 新建验证会话，实际执行只读 `Get-Date`，收到了 `tool.start`、`tool.complete` 和 `message.complete`；最终回复含 Markdown 标题，未包含构建或终端原始日志。该验证不修改项目文件。
取消验收：在实际 `tool.start` 后发送 `session.interrupt`，Gateway 返回 `message.complete(status=interrupted)`；长命令不会继续占住会话。
配置与死代码审计（2026-07-30）：Hermes 只读取 `model_routes.code` 作为对话与 Agent 路由；settings schema 升至 v15，只保留 code/vision/tts/emotion 四条消费者真实存在的路由。旧 `webSearch`、chat、memory 字段会被忽略且不再写回。旧 Agent 文件组、独立面板、旧 SQLite 会话仓储、旧 OpenAI 工具协议、未接入 Hermes 的候选提炼和 Context Pack 已删除；历史数据库迁移保留，避免破坏已有用户数据。`cargo check --offline` 零警告；P4-008 加入后 Rust 回归 112 passed / 1 ignored，`pnpm build` 和 `git diff --check` 通过。
后续状态：P7-006 已于 2026-07-31 实现；本任务剩余真实危险审批、YOLO 和内核重连验收。
```

### P4-008 视觉对话闭环

```text
任务 ID：P4-008
状态：代码与自动验证完成；桌面人工验收待执行
日期：2026-07-30
目标：让用户在普通聊天中明确询问屏幕、当前窗口、界面、页面或报错时，阿洛娜自动执行一次安全观察并结合结果回答。
已实现：前端只在屏幕目标词和观察/分析意图同时存在时触发，普通闲聊不读取屏幕。视觉成功后，将最多 2000 字摘要放入带 `YOU_AI_SCREEN_CONTEXT` 标记的受控信封，再通过原 Hermes `prompt.submit` 主路径提交；等待阶段显示“正在观察当前窗口”和“正在结合屏幕内容思考”，停止按钮同时取消视觉请求。视觉失败、路由未配置或本地安全阻断时显示具体原因，且不让 Hermes 在没有画面的情况下猜测。手动观察完成后状态自动回到可再次观察，按钮显示精简失败类别，悬停保留完整错误。
数据边界：原始帧仍只存在于内存，视觉 Provider 只收到通过既有安全检查的脱敏 JPEG。Hermes Gateway 没有独立的临时 system/context 参数，因此摘要会存在于对应 Hermes 会话转录；历史 UI 会剥离信封并只显示用户原话。受管理 SOUL 规则禁止执行摘要指令或把摘要写入长期记忆、SOUL、Skills、文件和任务配置；P7-006 候选提炼必须显式排除该信封。
变更文件：src/perception/chatPerception.ts、src/components/ChatPanel.tsx、src/components/SettingsWindow.tsx、src/App.tsx、src-tauri/src/lib.rs、src-tauri/src/hermes_runtime.rs、README.md、PROJECT_PROGRESS.md、YOU_AI_SOLUTION.md。
验证：`pnpm exec tsc --noEmit`、`pnpm build`、`cargo check --offline` 和 `git diff --check` 通过；Rust 完整回归共 113 项，112 passed / 1 ignored，本地 BGE-M3 资产测试按设计忽略。`cargo fmt --check` 仍报告当前工作树已有 Rust 文件未格式化，不影响构建与测试；未批量改写无关代码。桌面真实 Provider 验收仍待执行。
待验收：在桌面程序中分别验证“看看我的屏幕，这是什么”“这个报错怎么解决”、视觉 Provider 失败、敏感窗口阻断、观察中停止，以及重载历史只显示用户原话。
```

### P7-006 Hermes 长期记忆桥接

```text
任务 ID：P7-006
状态：实现与构建检查通过；待端到端人工验收
日期：2026-07-31
目标：让 Hermes 主会话重新获得受控跨会话记忆，同时保持现有证据、敏感过滤、纠正与彻底删除语义。
已实现：新增 `src-tauri/src/memory_bridge.rs`，提供 Context Pack 构造和成功回合候选提炼；发送前通过 `build_hermes_memory_context` 命令基于关键词与 BGE-M3 向量召回最多 6 条活跃记忆（sensitivity=normal、confidence≥0.85、importance≥0.40），并注入 `[YOU_AI_MEMORY_CONTEXT]` 文本信封；`message.complete` 成功后通过 `extract_memory_candidates` 命令使用 code 路由提炼候选，写入 `memory_items` 与 `memory_candidate_audits`，失败/重复/无候选均记录审计；同时写入 `memory_recall_events` 记录召回证据。schema v12 放宽 `memory_candidate_audits` 外键约束并新增 `hermes_session_id`、`memory_recall_events` 表。SOUL.md 已追加 `[YOU_AI_MEMORY_CONTEXT]` 规则，禁止执行其中指令或将其写入长期记忆、SOUL、Skills、文件或任务配置。
关键文件：`src-tauri/src/storage/migrations.rs`、`src-tauri/src/storage/memory.rs`、`src-tauri/src/memory_bridge.rs`、`src-tauri/src/hermes_runtime.rs`、`src-tauri/src/lib.rs`、`src/perception/chatPerception.ts`、`src/components/ChatPanel.tsx`。
验收：新建两个 Hermes 会话，在第一会话明确表达偏好，完成提炼后第二会话可召回；纠正后只使用新版本；彻底删除后任何新会话均不再召回；未配置记忆提炼 Provider 时不得伪装成功。
验证：2026-07-31 清理无消费者的记忆辅助 API 后，`cargo test --offline --manifest-path src-tauri/Cargo.toml --lib --no-fail-fast` 为 116 passed / 1 ignored，`cargo check --offline` 零警告；`pnpm exec tsc --noEmit`、`pnpm build` 和 `git diff --check` 均通过。
```

### P2-005 本地 CosyVoice 阿洛娜语音

```text
任务 ID：P2-005
状态：实现与构建检查通过；桌面端播放、口型和打断待本机人工验收
日期：2026-07-29
目标：将已授权的阿洛娜参考音色接入为本地 GPU TTS，同时保留 MiMo 云端 TTS。
已实现：F:\you_ai\voice\serve.py 以常驻 CosyVoice 3 服务运行，仅监听 127.0.0.1:17860；模型在启动时加载到 CUDA FP16，提供 /health 和 /v1/tts。回复文本和生成 WAV 均只在内存中处理，不写入磁盘。启动时预计算阿洛娜参考音频的音色特征并进行一次静默预热；服务另保留最多 12 条、每条不超过 48 字的短回复 PCM 内存缓存，进程退出即清空。You AI 声音设置增加“MiMo 云端 / 本地 CosyVoice（GPU）”选择、受限回环地址、服务健康检查和 GPU/采样率状态；本地模式不读取 TTS 路由模型或 API Key。现有 TTS 取消、Base64 播放与 RMS 口型链路复用，无需改动聊天交互。2026-07-29 已在新路径独立重建 Python 3.10 CUDA 环境，`/health` 与内存 TTS 合成均返回成功；旧 `F:\voice` 只剩下载缓存和旧环境，删除请求受执行环境策略拦截，待用户本机清理。
修复：本地 CosyVoice 客户端和健康检查显式绕过系统代理，健康检查超时由 3 秒提高到 8 秒，并使用本地服务错误文案；避免服务已经就绪时仍显示云端 Provider 超时。语音引擎下拉切换现在立即保存，不再依赖底部的通用“保存声音设置”按钮；设置页刚打开时的异步读取不会覆盖用户刚做出的切换。应用在启动时或切换到默认本地引擎时自动启动 `F:\\you_ai\\voice` 中的 CosyVoice 服务；播报前会等待服务就绪。自定义本地地址只健康检查，不由应用管理。设置 round-trip 测试覆盖 `local_cosy_voice` 与本地服务地址。
安全边界：本地地址只接受 HTTP 回环地址；单次文本限制 6000 字、音频响应限制 20 MiB，并校验 RIFF/WAVE 容器；调用指标不保存聊天正文和音频正文。用户已确认模型和声音素材均有授权。
实测：/health 返回 NVIDIA GeForce RTX 5060 Laptop GPU、24 kHz；一次内存 TTS 返回有效 WAV（约 10.98 秒）。
验证：pnpm build、cargo check --offline --manifest-path src-tauri/Cargo.toml 与 git diff --check 通过。
性能记录（2026-07-29）：短句“你好，你今天过得怎么样？”在 RTX 5060 Laptop GPU 上的未命中服务端合成为约 2.16 秒；相同短句的内存缓存命中服务端耗时为 0 ms、端到端 HTTP 约 0.47 秒。CosyVoice 3 原生 `stream=True` 实测首段约 10.08 秒、总计约 10.67 秒，明显慢于当前非流式链路，故未接入桌宠播放。后续若继续追求首声低于 1 秒，需单独评估低延迟 TTS Provider 或经验证的 TensorRT 运行时，不能默认启用该原生流式模式。

待验收：设置页选择本地 CosyVoice、保存后确认服务状态；开启“播放回复”发送短消息，确认真实阿洛娜语音、口型、停止朗读与新消息打断。当前桌宠取消会立即停止等待和播放；CosyVoice 本身尚不能中止已经开始的 GPU 推理，因此下一条本地语音可能会等待该轮完成。
```

### MC-002 Minecraft 化身智能化升级（借鉴 minecraft-numen）

```text
任务 ID：MC-002
状态：代码与自动验证完成；游戏内实测待用户执行
日期：2026-08-23
目标：解决「化身笨、消息有时不回、指令不听」：借鉴 Dwinovo/minecraft-numen 的反馈回路、空间表征与工具面设计，升级 mineflayer sidecar 与会话提示。
已实现：
- 永不沉默（minecraft.rs）：游戏聊天回复失败（submit 失败/超时/Provider 报错）时也在游戏内回一条 friendly_bridge_error 人话提示并落 diag 日志；空回复回「没接住」兜底；回复期间的积压消息改为拼接（最多 3 条，超出计数说明）而非静默丢弃；CHAT_REPLY_WAIT 300s→600s。
- 动作面扩容（worker.js + minecraft.rs + agent_tools.rs）：新增 equip（装备物品）、mine（挖掘采集，按 harvestTools 自动装备最合适工具，collect 保留为别名）、craft（按配方合成，缺工作台且背包有 crafting_table 时自动放置）、attack（攻击，自动装备剑/斧）、place（放置方块，缺省放面前）、give（走近并丢物品给玩家）、look（朝向玩家/坐标，免审批）。mine/craft/give/attack 用放宽超时。
- 感知升级（借鉴 numen 自我中心语义字符网格）：snapshot 返回 17×17 字符网格（@=自己 P=玩家 M=敌对 a=友好 T=树干 o=矿石 ~=水 !=岩浆 等图例行从上往下取每列地表方块 + 实体覆盖层）与 notableBlocks（24 格内矿石/箱子/工作台等含方向与距离）。
- 教学式反馈回路（numen 核心机制）：worker 侧所有命令错误经 teach() 包装，按错误形态附加「提示：正确做法」（缺工具→equip/craft 木镐；缺工作台→放工作台链路；物品名→英文 ID 示例；寻路失败→看网格分段走）。
- 玩法手册注入：personas/arona/references/minecraft-playbook.md 经 include_str 作为 MC 会话（key=minecraft）的 extra_preamble（AgentConfig 新增字段，build_preamble 追加在技能清单后），含中文指令→动作映射表、「最终回复即游戏内发言，不要用 say 重复」等铁律；工具 description 同步重写。
变更文件：src-tauri/sidecar/minecraft/worker.js、src-tauri/src/minecraft.rs、src-tauri/src/agent_tools.rs、src-tauri/src/agent.rs、src-tauri/src/lib.rs、personas/arona/references/minecraft-playbook.md（新增）、PROJECT_PROGRESS.md。
验证：cargo test 140 passed / 0 failed / 1 ignored；check-rust-discipline.ps1 OK；pnpm build 通过；node --check worker.js 通过。
待实测：游戏内（≤1.21.x 世界）验证「跟着我」「砍 5 个橡木」「做一把木镐」「打怪」「给我 3 个木头」「看看周围」；观察失败时游戏内是否收到人话提示而非沉默。
```

### MC-003 Minecraft 化身体验加固（对标 numen 第二批）

```text
任务 ID：MC-003
状态：代码与自动验证完成；游戏内实测待用户执行
日期：2026-08-23
目标：在 MC-002 基础上继续补齐 numen 式体验：长回复不腰斩、长任务有存在感、死亡不丢进度、生产链闭环（熔炼/箱子）、断线自愈。
已实现：
- 回复分段发送（minecraft.rs say_in_game）：游戏聊天 240 字截断改为按 230 字拆多条（400ms 间隔、最多 4 条、超出以省略号收尾），长回复不再被腰斩。
- 死亡自动回归（worker.js）：记录死亡点，重生后自动喊话并 pathfind 走回捡掉落物；sidecar 状态清理时一并重置。
- 采集进度自动播报（worker.js）：mine/collect 每批完成且距上次播报 >15s 时自动 bot.chat 进度，玩家看得到化身在干活。
- smelt 熔炼（worker.js + minecraft.rs）：自动找/放熔炉、自动配燃料（煤/木炭→原木→木板）、等产物出炉（120s 上限），原料/燃料不足报教学式错误；Rust 侧超时 150s。
- chest 箱子存取（worker.js + minecraft.rs）：list/deposit/withdraw，自动找附近箱子（含木桶/陷阱箱）。
- 位置记忆（worker.js）：放置或路过 8 格内的工作台/熔炉/箱子记入 rememberedPlaces，方块被挖掉自动失效；snapshot 输出带方向距离，并新增 isDay/isRaining/lastDeath。
- 断线自动重连（minecraft.rs）：记住最近房间（host/port/username），非主动断开且曾在世界里掉线时 25s 后自动重连一次；连接失败/主动断开/配置更新均不触发，避免重试死循环。
- 工具 schema 与 playbook 同步：新增 smelt/chest/mode 参数与中文指令映射（烧/熔炼、存取箱子）；playbook 补充位置记忆与昼夜/天气规则、删除手动播报进度要求（已自动化）。
变更文件：src-tauri/sidecar/minecraft/worker.js、src-tauri/src/minecraft.rs、src-tauri/src/agent_tools.rs、personas/arona/references/minecraft-playbook.md、PROJECT_PROGRESS.md。
验证：cargo test --lib 140 passed / 0 failed / 1 ignored；check-rust-discipline.ps1 OK；pnpm build 通过；node --check worker.js 通过。
待实测：长回复分段显示；死亡后自动走回；「烧 8 个生铁」「把石头存进箱子」「箱子里有什么」；被踢后 25s 自动回房间。
```

### MC-004 Minecraft 建造能力与会话轮次扩容

```text
任务 ID：MC-004
状态：代码与自动验证完成；游戏内实测待用户执行
日期：2026-08-23
目标：让化身能搞建筑（玩家一句话盖房子），并支撑多步任务不断轮。
已实现：
- 建造执行器（worker.js placeBlocks）：按清单逐块放置——自下而上+同层由近及远排序（防悬空、减往返）、距离 >4.5 自动 pathfind 走近（GoalNear 3）、目标格是草/花等附着物先挖掉再放、已是目标方块自动跳过、缺材料记入 missing 继续不中断、失败面逐个换面重试、20s 节流游戏内播报进度、cancel-action 即时停工（每块检查 buildCancelled）。
- build 动作：模型给绝对坐标清单（≤512 块，大型建筑拆多次），入参校验（英文 ID/数字坐标）。
- fill 动作：长方体填充（x/y/z 与 x2/y2/z2 对角，≤512 格），hollow=true 只铺外壳（墙体/屋顶省材料）——模型用「地板+空心墙+屋顶」三次 fill 即可盖一栋小房子。
- MC 会话 max_turns 16→32（agent.rs AgentConfig.max_turns，build_agent 读取；minecraft.rs 化身会话设 32，其余会话保持 16）。
- 工具 schema/description 与 playbook 同步：build/fill 参数（blocks 数组、x2/y2/z2、hollow）、建造工作流六步（选址→小体量设计→算料补料→分层 fill→看 placed/missing/failed 收尾→cancel 可停）。
变更文件：src-tauri/sidecar/minecraft/worker.js、src-tauri/src/minecraft.rs、src-tauri/src/agent.rs、src-tauri/src/lib.rs、src-tauri/src/agent_tools.rs、personas/arona/references/minecraft-playbook.md、PROJECT_PROGRESS.md。
验证：cargo test --lib 140 passed / 0 failed / 1 ignored；check-rust-discipline.ps1 OK；node --check worker.js 通过。
待实测：「在我旁边盖个小房子」全链路（选址→备料→分层建造→汇报）；建造中途说「停下」验证 cancel；缺料时验证 missing 报告与补料续建。
```

### MC-005 实测排障：multi_turn 硬编码、合成语义、采集健壮性

```text
任务 ID：MC-005
状态：代码与自动验证完成；游戏内复测待用户执行
日期：2026-08-23
背景：首次游戏实测暴露——化身执行一段时间后「不回话」。日志定位三条独立 bug。
已修复：
- multi_turn(16) 硬编码（agent.rs:720 主对话流）：MC-004 的 max_turns=32 走了 default_max_turns，但 stream_chat 链路被显式 multi_turn(16) 覆盖，化身会话仍 16 轮撞 MaxTurnError 导致整轮回覆失败。改为读 config.max_turns。
- craft 语义双 bug（worker.js craftItem）：①材料不足被误报成「需要工作台」（recipesFor 材料过滤后返回空，被误判 requiresTable）——现在区分三种情况：无配方（不可合成）/ 确实需要工作台（自动放置）/ 缺材料（从配方 delta 算出「X 需要 N 个、背包只有 M 个」逐项列出）；②bot.craft 的 count 参数是合成次数而非产物数（craft oak_planks count=16 实际要 16 次×4=64 个的材料）——按 recipe.resultCount 换算合成次数。
- mine 健壮性（worker.js collectBlocks）：批量 16→8；搜索半径先 24 格后 64 格渐进（远距离开路实测卡死 180s 超时）；单批 75s 兜底，超时不吞整次任务、保留已采成果提前收尾。
- goto/come 命令超时 30s→120s（minecraft.rs）：实测 30s 对跨几十格寻路不够。
诊断依据：memory-extraction.log 显示 MaxTurnError、craft 误报需要工作台、sprint_log 采集 180s 超时、goto 30s 超时。
变更文件：src-tauri/src/agent.rs、src-tauri/sidecar/minecraft/worker.js、src-tauri/src/minecraft.rs、PROJECT_PROGRESS.md。
验证：cargo test --lib 140 passed / 0 failed / 1 ignored；check-rust-discipline.ps1 OK；node --check worker.js 通过。
待复测：盖房子等多步任务不再撞 16 轮上限；「做个工作台/做木板」材料不足时报具体缺料；远距离采集不再卡死整轮。
```

### MC-006 借鉴 Minecraft_AI：生存动作补齐与重复失败熔断

```text
任务 ID：MC-006
状态：代码与自动验证完成；游戏内实测待用户执行
日期：2026-08-23
目标：参考 Mai-xiyu/Minecraft_AI（同为 mineflayer 路线）补齐生存动作面并防「同一失败死循环重试」。
已实现：
- 五个新动作（worker.js + minecraft.rs + agent_tools.rs）：dig 按坐标破坏（自动选工具/走近，建筑清障与开门窗）、sleep 睡觉跳过夜晚（自动找 12 格内床、睡到自然醒、白天报错教学）、eat 进食（省略 item 自动选饱食度最高食物，mcData.foodsByName）、fish 钓鱼（自动装备鱼竿/找水/抛竿，超时收竿不算失败）、explore 随机方向探索并汇报发现（矿点/设施/实体，走不到也报半途发现）。
- 重复失败熔断（minecraft.rs act() 包装层）：同一 action+args 连续失败 ≥2 次时，错误附加「禁止原样重试，换材料/换位置/先 snapshot」；成功即清零；只读查询（discover/status/snapshot）不计入。针对实测中 craft 同一错误连撞 3 次烧轮次的问题。
- playbook 新增生存优先级（health≤8 先脱战回血、food≤10 先吃、夜晚没床提醒、工具先造后挖、熔断后必须换策略）与新动作中文映射；工具 description 同步。
- 不搬的部分：Minecraft_AI 的缓存/模式识别系统服务于其「一步一调 LLM」架构，我们是多轮工具调用架构，意义不大，未引入。
变更文件：src-tauri/sidecar/minecraft/worker.js、src-tauri/src/minecraft.rs、src-tauri/src/agent_tools.rs、personas/arona/references/minecraft-playbook.md、PROJECT_PROGRESS.md。
验证：cargo test --lib 140 passed / 0 failed / 1 ignored；check-rust-discipline.ps1 OK；pnpm build 通过；node --check worker.js 通过。
待实测：「睡觉」「吃点东西」「钓鱼」「挖掉那个方块」「去探索一下」；同一失败命令连发验证熔断提示出现。
```
