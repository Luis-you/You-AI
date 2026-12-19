# ADR-0008：Windows 链接产物显式声明 Common Controls v6 manifest 依赖

- 状态：已接受
- 日期：2026-09-30
- 来源任务：AG 框架升级批次的构建排障（`build.rs` manifestdependency 修复）

## 背景

2026-09-30 起，本机 cargo 注册表缓存被清理后触发全量重建，此后所有 `you-ai` 链接产物（主程序、`--lib` 测试 exe）**运行即 `0xc0000139`（STATUS_ENTRYPOINT_NOT_FOUND）**，编译与链接本身完全成功。旧产物（2026-08-24 构建的测试 exe）在同一系统上仍可正常运行，证明系统环境无恙，问题出在新链接产物自身。

## 决策

在 `src-tauri/build.rs` 中通过 `cargo:rustc-link-arg` 显式注入：

```
/manifestdependency:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'
```

使所有链接产物的嵌入 manifest 声明 Common Controls v6 SxS 程序集依赖，不再依赖依赖树中具体 crate 是否随对象文件传播 `manifestdependency` pragma。

## 实测证据

1. 对故障 exe 的导入表逐项与 `C:\Windows\System32` 导出表比对：唯一无法解析的导入是 `comctl32.dll` 的 `TaskDialogIndirect`（同属 v6-only 的还有 `SetWindowSubclass`/`RemoveWindowSubclass`/`DefSubclassProc`）。这些 API 只存在于 Common Controls **v6** SxS 程序集；`System32\comctl32.dll` 是 v5 兼容实现，不导出它们。
2. 新 exe 的 manifest 中不含 `Microsoft.Windows.Common-Controls` 依赖（字节级 grep 为零），而当前依赖树确实把调用这些 v6 API 的 GUI 代码（comctl32/gdi32/dwmapi/shell32 导入块）链进了产物——旧（8-24）exe 则完全没有这些导入。manifest 与导入表不匹配 → 加载器把 comctl32 解析到 v5 → 入口点缺失。
3. 注入 manifest 依赖后重链，`cargo test --lib` 全量通过（156 passed / 0 failed / 1 ignored），exe 正常启动。

## 被拒替代方案

- **依赖 crate 的 pragma 自然传播**：`windows` 系 crate 只在特定 feature 下随对象文件发出 `/manifestdependency` pragma，feature 统一集随依赖图变化（如 D-011 移除伞 crate 后）——传播路径不可靠，本次故障即为实证。
- **按 PATH 遮蔽方向排查**：一度怀疑 Git Bash/mingw64/Strawberry Perl 等目录的 DLL 遮蔽系统 DLL（这些目录确有旧版 `vcruntime140.dll` 等）。被 `env -i` 纯 System32 PATH 下仍 0xc0000139 证伪。此排查仍有价值：vendored OpenSSL 构建必须 Strawberry Perl 在 PATH 首位（msys Perl 被 Configure 拒绝），且 Perl 的 bin 目录会让测试进程加载错 DLL——构建期与运行期 PATH 要求不同，已在本轮排障中确认。
- **全量 `cargo clean` 重建**：执行后故障依旧（构建增量状态被排除），最终靠 manifest 修复。

## 后果与剩余风险

- 所有链接产物（主程序、测试、示例）的 manifest 都会带 Common-Controls v6 依赖；与 crate pragma 重复时链接器去重，无副作用。
- 代价是构建脚本承担了一条链接参数：升级工具链/SDK 或迁移出 MSVC 链接器时需复核该参数格式。
- 该修复只解决 manifest 缺失；若未来依赖树链入其它 SxS 程序集（如 DPI-aware comctl32 变体）的独占 API，同样需要显式声明。
