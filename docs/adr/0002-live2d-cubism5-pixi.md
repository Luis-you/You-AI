# ADR-0002：Live2D 采用 Cubism Core 5 + PixiJS，参数绑定由应用侧 Manifest 完成

- 状态：已接受
- 日期：2026-07-26
- 来源任务：P0-003、P0-004

## 背景

默认 Live2D 模型为阿洛娜 4.6（用户拥有完整权利，可由 Git 追踪）。该模型为 Cubism `model3.json` Version 3、MOC3 v5，含两张 8192 纹理、物理文件、17 个表情文件和独立 Idle 动作文件；但原模型 JSON 未声明 EyeBlink、LipSync 或 Motion Group，且模型目录含非 ASCII 路径。项目要求不修改模型原文件。

## 决策

- 渲染栈采用 Cubism Core 5（支持 MOC3 v5）+ PixiJS + `pixi-live2d-display` 适配层，使用 Pixi 共享 ticker 驱动绘制，当前固定 60 FPS；启用 `preserveDrawingBuffer` 以稳定透明画布验收。
- 构建时生成 ASCII 路径的运行时资产副本并重写 `model3.json` 引用；原始模型资产保持不变。开发时由 Vite 提供私有资产，构建时复制到本机产物。
- 眨眼、呼吸、视线、口型、Idle 和表情注册全部由应用侧 Manifest（`src/live2d/aronaManifest.ts`）绑定，参数映射：眨眼 `ParamEyeLOpen/ParamEyeROpen`，口型 `ParamMouthOpenY/ParamMouthForm`，视线 `ParamEyeBallX/Y`，头部 `ParamAngleX/Y/Z`，身体 `ParamBodyAngleX/Y/Z`，呼吸 `ParamBreath`。
- 视线采用本地软注意力：逐帧插值、眨眼、呼吸和微动作始终由本地 Avatar 控制器生成；后续 LLM 只允许低频输出结构化 `attention_mode`，不得逐帧控制参数，Provider 超时回退 `idle`。

## 实测证据

- P0-003：浏览器 420×640 画布有 18,551 个非透明像素，模型非空白、比例正确、固定 60 FPS；资源错误可诊断。
- P0-004：眨眼、呼吸、全局鼠标软注意力、口型接口（接收 0–1 语音能量值）、Idle 和基础表情绑定后，原生 Tauri 调试包实测正常渲染，"Live2D 就绪"验收通过。
- `pnpm build`、`cargo test`、`pnpm tauri build --debug --no-bundle` 均通过。

## 被拒替代方案

- **直接集成官方 Cubism SDK for Web 全量框架**：适配与维护成本高，`pixi-live2d-display` 已覆盖所需的加载、参数与表情控制。
- **修改模型 `model3.json` 补声明**：违反"不修改模型原文件"约束；应用侧 Manifest 同样解决且可对未来模型复用。
- **由 LLM 驱动视线/表情逐帧参数**：延迟和费用不可接受，且 Provider 故障会卡死渲染循环；渲染循环不调用 LLM 是核心原则。

## 后果与剩余风险

- Cubism Core 5 的发布授权需在发布前复核官方协议（B-005）；现有第三方模型均禁止商业使用。
- 当前固定 60 FPS，低功耗 30 FPS 模式尚未实现。
- 口型接口等待阶段 2 TTS 音频管线提供实际能量输入。
- 更换或新增模型时需为其建立同等的应用侧 Manifest；模型缺少动作/表情时按方案回退 neutral。
