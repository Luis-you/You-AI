# ADR-0001：桌面外壳采用 Tauri 2 + Rust 模块化单体与透明置顶桌宠窗口

- 状态：已接受
- 日期：2026-07-26
- 来源任务：P0-001、P0-002

## 背景

You AI 需要一个常驻 Windows 桌面的透明桌宠窗口：无边框、始终置顶、可拖动、可切换鼠标穿透，且窗口位置跨重启恢复。同时项目后续依赖大量 Windows 原生能力（Graphics Capture、UIA、全局热键、凭据管理器、Job Object），要求宿主框架与 Rust 系统层集成顺畅、常驻内存占用低。

## 决策

- 桌面框架采用 Tauri 2 + Rust stable + Tokio，首版保持模块化单体，不拆微服务、不使用 Docker。
- 前端采用 React 19 + TypeScript + Vite，只负责界面，不承载安全策略。
- 主窗口透明、无边框、始终置顶、无阴影，默认逻辑尺寸 420×640；位置和尺寸由官方 `tauri-plugin-window-state` 插件保存与恢复。
- 鼠标穿透由 Rust IPC 控制 `set_ignore_cursor_events`，状态只保存在运行时、不跨重启持久化；`Ctrl+Shift+Y` 全局快捷键用于穿透后恢复交互。
- 拖动通过显式 `startDragging()` 处理器实现；窗口控制提供最小化和关闭。

## 实测证据

- P0-001：`pnpm build`、`pnpm tauri build --debug --no-bundle`、`cargo test` 均通过，`pnpm tauri dev` 启动响应正常的原生 WebView2 窗口；960×640 与最小 720×480 视口无溢出、无控制台错误。
- P0-002：原生 WebView2 在本机 DPR 1.5 下透明边缘无黑边；浏览器 420×640/DPR 1.5 与 360×520/DPR 1 无溢出。关闭并重启后窗口从 `(534,352)` 恢复到相同位置，启动状态为可点击。穿透切换与全局热键恢复实测可用。
- 工具链锁定 Rust 1.97.1 MSVC minimal，已在 Node.js 24 + pnpm 11 + VS2022 C++ + WebView2 Runtime 环境验证。

## 被拒替代方案

- **Electron**：常驻内存和进程开销显著更高，与 Rust 系统层（Capture/UIA/DPAPI/Job Object）集成需要额外原生模块层；与"主程序空闲内存 ≤ 350 MB"目标冲突。
- **纯 Win32 / WinUI 原生**：桌宠、聊天、设置等界面迭代成本高，缺少成熟的 Live2D Web 渲染生态。
- **首版微服务/消息队列架构**：违反 KISS/YAGNI；主进程内 typed events 足够，Worker 隔离另由 sidecar IPC 解决。

## 后果与剩余风险

- 前端运行于 WebView2，Live2D 渲染依赖其 WebGL 实现；当前机器实测正常。
- 自动化拖动 API 无法独立报告坐标变化，位置持久化链路由系统窗口移动模式验证。
- 多显示器间迁移与不同 DPI 显示器下的窗口行为尚未实测，与 V-001 一并保留为后续验证项。
