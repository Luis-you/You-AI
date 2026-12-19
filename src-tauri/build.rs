use std::path::Path;

fn watch_dist(path: &Path) {
    if path.is_file() {
        println!("cargo:rerun-if-changed={}", path.display());
        return;
    }

    if let Ok(entries) = path.read_dir() {
        for entry in entries.flatten() {
            watch_dist(&entry.path());
        }
    }
}

fn main() {
    watch_dist(Path::new("../dist"));
    // 2026-09：cargo 缓存重拉后全量重建，测试/主程序 exe 运行即 0xc0000139
    // （STATUS_ENTRYPOINT_NOT_FOUND）——依赖树里的 GUI 代码（comctl32 的
    // TaskDialogIndirect/SetWindowSubclass 等 v6-only API）被链入产物，但
    // Common Controls v6 的 SxS manifest 依赖未随链接进入。显式补齐 manifest
    // 依赖，让 comctl32 解析到 v6 程序集（不依赖具体 crate 是否带 pragma）。
    println!(
        "cargo:rustc-link-arg=/manifestdependency:type='win32' \
         name='Microsoft.Windows.Common-Controls' version='6.0.0.0' \
         processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
    );
    tauri_build::build()
}
