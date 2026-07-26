# ADR-0004：本地模型基线：Whisper `large-v3-turbo` Q5_0 CUDA 优先，BGE-M3 INT8 ONNX CPU

- 状态：已接受
- 日期：2026-07-26
- 来源任务：P0-006

## 背景

本地优先原则要求语音识别和记忆嵌入默认在本机完成，断网或本地模型故障时不得自动把语音、记忆内容上传云端。目标机器为 AMD Ryzen 7 H 260（8C/16T）、32 GB RAM、RTX 5060 Laptop 8 GB VRAM。需要在该机器上冻结量化规格、加速路径和降级策略。

## 决策

- STT 固定 Whisper.cpp `large-v3-turbo` Q5_0。默认使用已验证的 CUDA 12.4 运行时；Worker 启动时探测 CUDA，仅在探测失败或可用显存低于 1.5 GiB 时回退 CPU/8 线程。
- Embedding 固定 BGE-M3 INT8 ONNX，CPU/8 intra-op 线程，按需懒加载；GPU 加速不在首版范围。
- 两者由 Local Model Worker 串行调度：PTT 转写与向量推理不并发执行，避免 CPU 争用。
- 降级策略：Whisper 不可用时降级为文本输入；BGE-M3 不可用时降级为 FTS 关键词检索；均不自动上传本地内容到云端。
- 8 GB 显存不运行 MiMo 本地版本；Whisper 之外首版不新增 GPU 大模型。

## 实测证据

两次完整基准运行（`scripts/setup-p0-006-bench.ps1` 下载并校验 SHA-256，`scripts/run-p0-006-bench.ps1` 执行）：

| 模型 | 配置与输入 | 结果 | 峰值工作集 |
|---|---|---|---|
| Whisper | Q5_0，CUDA 12.4，RTX 5060（compute capability 12.0），公开 11 秒 JFK WAV | 完整转写 1.49 s，固定短语校验通过，模型载入 CUDA 573.45 MiB | 404.6 MiB |
| Whisper | Q5_0，CPU/8 线程，同一 WAV | 独立进程完整转写 10.91–11.57 s，校验通过 | 808.3–808.8 MiB |
| BGE-M3 | INT8 ONNX，batch 1 / 16 tokens | 首次会话加载 4.86 s；推理中位 14.12–15.01 ms；1024 维单位向量 | 868.7–1005.8 MiB |
| BGE-M3 | INT8 ONNX，batch 8 / 20 tokens | 首次会话加载 4.80 s；推理中位 75.40–75.77 ms | 907.8–1086.2 MiB |

当前 ONNX Runtime 仅报告 `CPUExecutionProvider`，故 BGE-M3 保持 CPU。

## 被拒替代方案

- **更小的 Whisper 模型（medium/small）**：CUDA 路径下 `large-v3-turbo` 已达 1.49 s/11 s 音频，无需以精度换速度；CPU 回退场景可接受约 11 s 的降级体验。
- **云端 STT（如 `mimo-v2.5-asr`）作为默认**：违反本地优先；断网时语音输入完全不可用。可作为用户显式选择的能力路由项，不作默认。
- **BGE-M3 GPU 推理**：当前 ONNX Runtime 无 CUDA Provider，且 batch 1 中位约 14–15 ms 已远低于检索延迟预算，收益不足。

## 后果与剩余风险

- 基准是独立进程冷启动结果，不代表常驻 Worker 的首段流式延迟；"PTT 到 STT 首段 < 1.5 s"目标待阶段 2 常驻 Worker 验证。
- 长音频、打断和 Whisper/游戏等显存竞争策略待阶段 2 真实音频管线验证。
- BGE 会话加载约 4.8 s（热缓存 0.81–2.87 s）必须与每次推理分开计量，不能算入检索热路径。
- Worker 集成（sidecar IPC、崩溃重启）尚未实现，属于阶段 2。
