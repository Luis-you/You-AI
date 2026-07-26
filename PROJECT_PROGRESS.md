# You AI 项目进度

> 本文是项目实际状态的唯一事实源，面向持续 Vibe Coding 和 AI 交接。
> 最后更新：2026-07-26。
> 当前阶段：阶段 0 - 风险 PoC。
> 当前可运行状态：Tauri 2 透明置顶桌宠窗口可运行，Live2D 和业务功能尚未接入。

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
| 测试 | 前端生产构建、Tauri debug build、Rust test、原生窗口和响应式回归已通过；当前 2 个 Rust 单元测试 |
| 当前阶段 | 阶段 0 风险 PoC，P0-001/P0-002 已完成 |
| 默认 Live2D | P0-003 首选 N.E.K.O `mao_pro`；MVP 默认待加载 PoC 后确认 |
| AI Provider | MiMo 优先，接口尚未实测 |
| 本地模型 | Whisper.cpp、BGE-M3，规格尚未基准冻结 |
| 数据库 | 计划使用 SQLite/SQLCipher，尚未创建 schema |

## 已完成

### 项目与文档

- [x] 在 `F:\you_ai` 初始化 Git 仓库，默认分支为 `main`。
- [x] 配置内网远程 `origin`。
- [x] 完成 AI 桌宠总体技术方案。
- [x] 完成 N.E.K.O 参考项目专项评审。
- [x] 建立 README、技术方案和 AI 进度交接文档分层。
- [x] 将私有模型、参考仓库、密钥、运行数据和构建输出加入 `.gitignore`。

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

## 正在进行

当前没有已开始但未完成的编码任务。下一任务为 `P0-003`，首选模型为 N.E.K.O `mao_pro`。

## 下一任务

严格按优先级推进。一次默认只执行一个任务。

| ID | 优先级 | 任务 | 交付物 | 完成条件 |
|---|---|---|---|---|
| P0-003 | P0 | N.E.K.O `mao_pro` 模型加载 PoC | 加载本地 `mao_pro` 的最小渲染页 | 模型非空白、比例正确，30/60 FPS 可切换，资源错误可诊断 |
| P0-004 | P0 | Live2D 参数绑定 PoC | 应用侧 Avatar Manifest | 眨眼、呼吸、视线、口型可独立驱动，不修改模型原文件 |
| P0-005 | P0 | MiMo Provider 连通性验证 | 独立 smoke test 和能力记录 | 文本、视觉、TTS 分别记录模型 ID、流式、延迟、限流和费用 |
| P0-006 | P0 | 本地模型基准 | Whisper/BGE-M3 基准报告 | 记录 CPU/GPU、内存、显存、延迟和降级规格 |
| P0-007 | P0 | SQLite 能力 PoC | SQLCipher、FTS5、`sqlite-vec` 最小验证 | Windows 打包环境可加载，迁移与索引重建通过 |
| P0-008 | P1 | Windows Capture/UIA PoC | 单窗口捕获和结构摘要样例 | 多显示器/DPI 可用，密码控件可识别并过滤 |
| P0-009 | P1 | 阶段 0 ADR 汇总 | `docs/adr/` 下的决策记录 | 每项高风险依赖都有实测结论或替代方案 |

推荐下一步：`P0-003`。不要在 Live2D PoC 完成前实现记忆、情绪或代码代理。

## 阶段状态

| 阶段 | 状态 | 说明 |
|---|---|---|
| 0 风险 PoC | 进行中 | P0-001/P0-002 已完成，下一项 P0-003 |
| 1 桌宠骨架 | 未开始 | 依赖阶段 0 结论 |
| 2 语音闭环 | 未开始 | 依赖音频和 TTS PoC |
| 3 记忆 v1 | 未开始 | 依赖数据库 PoC |
| 4 屏幕理解 | 未开始 | 依赖 Capture/UIA PoC |
| 5 情绪与主动性 | 未开始 | 依赖基础对话、记忆和 Avatar |
| 6 代码代理 | 未开始 | 依赖 Policy/Tool Worker 设计落地 |
| 7 巩固与发布 | 未开始 | 依赖前述阶段完成 |

## 已冻结约束

以下决策在出现实测证据前不应随意修改：

- Tauri 2 + Rust 模块化单体。
- 主窗口透明、无边框、始终置顶，位置/尺寸由官方窗口状态插件恢复；鼠标穿透默认关闭且不跨重启持久化，`Ctrl+Shift+Y` 作为恢复热键。
- React + TypeScript 前端。
- SQLite/SQLCipher 单一事实源。
- 两个隔离 Worker：本地模型和工具执行。
- Provider 能力适配，不在领域层写死 MiMo SDK。
- 默认屏幕感知关闭，首次启动引导选择。
- 音色克隆关闭。
- 代码代理首发 L3，高风险操作确认。
- P0-003 首选 N.E.K.O `mao_pro`；玛丽偶像 4K/8K 保留为后续备选，MVP 默认在加载 PoC 后确认。
- 三个现有 Live2D 模型允许非商业使用和重新分发，但禁止商业使用；源码 Git 与资产打包分离。
- 原始截图和音频默认不落盘。

修改冻结约束需要：实测问题、替代方案、影响范围、迁移成本和 ADR。

## 阻塞与待确认

| ID | 事项 | 影响 | 当前处理 |
|---|---|---|---|
| B-001 | MiMo 账户实际模型 ID、API、价格和限流未知 | 阻塞正式 Provider 接入 | P0-005 实测 |
| B-002 | MiMo TTS 流式和预置音色授权未知 | 阻塞语音发布 | 首版保持 Adapter，克隆关闭 |
| B-003 | 月度 API 预算未设定 | 阻塞费用硬上限 | Provider 配置阶段确认 |
| B-004 | 三个模型禁止商业使用 | 阻塞任何包含这些资产的商业版本 | 项目当前保持非商业；商业版本必须替换资产或另购授权 |
| B-005 | Cubism SDK/Core 兼容版本未实测 | 阻塞 Live2D 技术锁定 | P0-003 验证 |
| B-006 | Whisper/BGE-M3 最终量化规格未知 | 影响资源和延迟 | P0-006 基准 |
| B-007 | `sqlite-vec` 与 SQLCipher 的 Windows 打包兼容性未知 | 影响存储方案 | P0-007 验证 |

## 本地资产清单

| 资产 | 路径 | 状态 |
|---|---|---|
| N.E.K.O `mao_pro` | `assets/live2d/neko-mao-pro/` | P0-003 首选；引用完整、允许非商业重新分发、Git 忽略 |
| 玛丽偶像 4K | `assets/live2d/mari-idol-4k/玛丽偶像4K_vts/` | 已解压、引用完整、后续备选、允许非商业重新分发、Git 忽略 |
| 玛丽偶像 8K | `assets/live2d/mari-idol-8k/玛丽偶像 _vts/` | 已解压、引用完整、高清备选、允许非商业重新分发、Git 忽略 |
| N.E.K.O 源码 | `.reference/N.E.K.O/` | `main@3412ed5`、Git 忽略 |

## 已知清理项

- `.reference/N.E.K.O-metadata-cache/` 是首次稀疏克隆失败留下的约 10.25 MB 缓存。它已被 Git 忽略且不影响开发；删除前需要用户确认。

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

不要粘贴大段日志或代码 diff。只记录下一位 AI 能据此继续工作的事实。
