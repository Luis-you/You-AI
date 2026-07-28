fn main() {
    if let Err(error) = you_ai_lib::code_agent::worker_main() {
        eprintln!("code-tool-worker failed: {error}");
        std::process::exit(1);
    }
}
