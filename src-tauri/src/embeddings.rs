use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub const BGE_M3_MODEL_ID: &str = "bge-m3-int8-onnx-cpu-v1";
pub(crate) const EMBEDDING_DIMENSION: usize = 1_024;

const MODEL_ROOT_ENV: &str = "YOU_AI_LOCAL_MODEL_ROOT";
pub(crate) const MAX_EMBEDDING_BATCH_SIZE: usize = 8;
const MAX_TEXT_CHARS: usize = 8_256;
const MAX_RESPONSE_BYTES: usize = 512 * 1024;
const WORKER_TIMEOUT: Duration = Duration::from_secs(90);
const WORKER_SCRIPT: &str = include_str!("../resources/bge_m3_worker.py");

#[derive(Serialize)]
struct WorkerRequest<'a> {
    texts: &'a [String],
}

#[derive(Deserialize)]
struct WorkerResponse {
    dimension: Option<usize>,
    embeddings: Option<Vec<Vec<f32>>>,
    error: Option<String>,
}

pub fn embed_texts(texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
    validate_texts(texts)?;
    let model_root = resolve_model_root()?;
    let script_path = ensure_worker_script()?;
    let request = serde_json::to_vec(&WorkerRequest { texts })
        .map_err(|error| format!("无法序列化本地嵌入请求：{error}"))?;
    let python_path = model_root.join("python-deps");

    let mut worker = Command::new("python")
        .arg(&script_path)
        .arg("--model-root")
        .arg(&model_root)
        .env("PYTHONPATH", python_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("无法启动本地 BGE-M3 Worker：{error}"))?;
    let mut stdin = worker
        .stdin
        .take()
        .ok_or_else(|| "本地 BGE-M3 Worker 未提供输入管道。".to_string())?;
    stdin
        .write_all(&request)
        .and_then(|_| stdin.flush())
        .map_err(|error| format!("无法发送本地嵌入请求：{error}"))?;
    drop(stdin);

    let stdout = worker
        .stdout
        .take()
        .ok_or_else(|| "本地 BGE-M3 Worker 未提供输出管道。".to_string())?;
    let stdout_reader = std::thread::spawn(move || {
        let mut response_bytes = Vec::new();
        stdout
            .take((MAX_RESPONSE_BYTES + 1) as u64)
            .read_to_end(&mut response_bytes)
            .map_err(|error| format!("无法读取本地嵌入结果：{error}"))?;
        Ok::<_, String>(response_bytes)
    });
    let started = Instant::now();
    let exit_status = loop {
        if let Some(status) = worker
            .try_wait()
            .map_err(|error| format!("无法检查本地 BGE-M3 Worker：{error}"))?
        {
            break status;
        }
        if started.elapsed() >= WORKER_TIMEOUT {
            let _ = worker.kill();
            let _ = worker.wait();
            let _ = stdout_reader.join();
            return Err("本地 BGE-M3 Worker 超时，已停止；可继续使用关键词检索。".to_string());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let response_bytes = stdout_reader
        .join()
        .map_err(|_| "本地 BGE-M3 Worker 读取线程异常结束。".to_string())??;
    if !exit_status.success() {
        return Err("本地 BGE-M3 Worker 异常退出；可继续使用关键词检索。".to_string());
    }
    if response_bytes.len() > MAX_RESPONSE_BYTES {
        return Err("本地 BGE-M3 Worker 返回异常过长的结果。".to_string());
    }
    let response: WorkerResponse = serde_json::from_slice(&response_bytes)
        .map_err(|_| "本地 BGE-M3 Worker 返回了无效结果。".to_string())?;
    if let Some(error) = response.error {
        return Err(format!("本地 BGE-M3 Worker 失败：{error}"));
    }
    if response.dimension != Some(EMBEDDING_DIMENSION) {
        return Err("本地 BGE-M3 Worker 返回了错误的向量维度。".to_string());
    }
    let embeddings = response
        .embeddings
        .ok_or_else(|| "本地 BGE-M3 Worker 未返回向量。".to_string())?;
    if embeddings.len() != texts.len()
        || embeddings
            .iter()
            .any(|embedding| !valid_embedding(embedding))
    {
        return Err("本地 BGE-M3 Worker 返回了无效向量。".to_string());
    }
    Ok(embeddings)
}

pub fn memory_embedding_text(subject: &str, content: &str) -> String {
    format!("{subject}\n{content}")
}

fn validate_texts(texts: &[String]) -> Result<(), String> {
    if !(1..=MAX_EMBEDDING_BATCH_SIZE).contains(&texts.len()) {
        return Err(format!(
            "单次嵌入数量必须在 1 到 {MAX_EMBEDDING_BATCH_SIZE} 之间。"
        ));
    }
    if texts
        .iter()
        .any(|text| text.trim().is_empty() || text.chars().count() > MAX_TEXT_CHARS)
    {
        return Err(format!(
            "嵌入文本不能为空且不能超过 {MAX_TEXT_CHARS} 个字符。"
        ));
    }
    Ok(())
}

pub(crate) fn valid_embedding(embedding: &[f32]) -> bool {
    embedding.len() == EMBEDDING_DIMENSION && embedding.iter().all(|value| value.is_finite())
}

fn resolve_model_root() -> Result<PathBuf, String> {
    if let Some(root) = std::env::var_os(MODEL_ROOT_ENV).map(PathBuf::from) {
        return validate_model_root(root);
    }

    let mut candidates = Vec::new();
    // 发布形态优先：可执行文件旁的 `models/bge-m3`（打包时随产物分发）。
    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(dir) = current_exe.parent() {
            candidates.push(dir.join("models"));
        }
    }
    // 用户数据目录：开发机与终端用户都把模型放进 AppData（D-008：
    // 历史版本还回退到仓库内 `.tmp-p0-006` 基准目录，打包分发后必然静默失效）。
    if let Ok(data_dir) = crate::storage::default_data_dir() {
        candidates.push(data_dir.join("models"));
    }
    candidates
        .into_iter()
        .find_map(|candidate| validate_model_root(candidate).ok())
        .ok_or_else(|| {
            format!(
                "找不到本地 BGE-M3 模型，语义召回暂不可用（仍会使用关键词检索）。\
                 请把模型放到「程序目录\\models」或「数据目录\\models」下（需含 bge-m3\\onnx\\model_int8.onnx、\
                 bge-m3\\tokenizer.json 与 python-deps），或用环境变量 {MODEL_ROOT_ENV} 指定目录。"
            )
        })
}

fn validate_model_root(root: PathBuf) -> Result<PathBuf, String> {
    let model = root.join("bge-m3").join("onnx").join("model_int8.onnx");
    let tokenizer = root.join("bge-m3").join("tokenizer.json");
    let python_dependencies = root.join("python-deps");
    if model.is_file() && tokenizer.is_file() && python_dependencies.is_dir() {
        Ok(root)
    } else {
        Err("指定的本地 BGE-M3 目录不完整。".to_string())
    }
}

fn ensure_worker_script() -> Result<PathBuf, String> {
    let data_dir = crate::storage::default_data_dir()?;
    let worker_dir = data_dir.join("workers");
    fs::create_dir_all(&worker_dir)
        .map_err(|error| format!("无法创建本地嵌入 Worker 目录：{error}"))?;
    let script_path = worker_dir.join("bge_m3_worker.py");
    let current = fs::read_to_string(&script_path).ok();
    if current.as_deref() != Some(WORKER_SCRIPT) {
        fs::write(&script_path, WORKER_SCRIPT)
            .map_err(|error| format!("无法写入本地嵌入 Worker：{error}"))?;
    }
    Ok(script_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedding_validation_rejects_bad_shape_and_values() {
        assert!(valid_embedding(&vec![0.0; EMBEDDING_DIMENSION]));
        assert!(!valid_embedding(&vec![0.0; EMBEDDING_DIMENSION - 1]));
        let mut invalid = vec![0.0; EMBEDDING_DIMENSION];
        invalid[0] = f32::NAN;
        assert!(!valid_embedding(&invalid));
    }

    #[test]
    fn memory_embedding_text_keeps_subject_and_content_separate() {
        assert_eq!(
            memory_embedding_text("用户偏好", "简洁回复"),
            "用户偏好\n简洁回复"
        );
    }

    #[test]
    #[ignore = "requires local BGE-M3 assets"]
    fn local_bge_worker_returns_a_unit_vector() {
        let embeddings = embed_texts(&["离线嵌入验证文本。".to_string()])
            .expect("embed with local BGE-M3 worker");
        assert_eq!(embeddings.len(), 1);
        let squared_norm = embeddings[0].iter().map(|value| value * value).sum::<f32>();
        assert!((squared_norm.sqrt() - 1.0).abs() < 0.001);
    }
}
