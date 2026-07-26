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
    tauri_build::build()
}
