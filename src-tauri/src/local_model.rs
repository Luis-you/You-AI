use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

use crate::local_model_protocol::{
    MAGIC, MAX_DURATION_SECONDS, MAX_SAMPLES, MIN_SAMPLES, SAMPLE_RATE_HZ, VERSION,
};

const WORKER_TIMEOUT: Duration = Duration::from_secs(90);
const MODEL_ROOT_ENV: &str = "YOU_AI_LOCAL_MODEL_ROOT";

#[derive(Default)]
pub struct LocalModelState {
    busy: Arc<AtomicBool>,
}

pub struct TranscriptionLease(Arc<AtomicBool>);

impl Drop for TranscriptionLease {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl LocalModelState {
    pub fn begin_transcription(&self) -> Result<TranscriptionLease, String> {
        if self
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err("阿洛娜正在转写上一段语音，请稍候。".to_string());
        }

        Ok(TranscriptionLease(Arc::clone(&self.busy)))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PttTranscriptionInput {
    pub request_id: String,
    pub pcm: Vec<i16>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PttTranscription {
    pub request_id: String,
    pub content: String,
    pub duration_ms: u64,
    pub backend: String,
}

#[derive(Deserialize)]
struct WorkerResponse {
    content: Option<String>,
    backend: Option<String>,
    error: Option<String>,
}

pub fn validate_ptt_input(input: &PttTranscriptionInput) -> Result<(), String> {
    let request_id = input.request_id.trim();
    if request_id.is_empty() || request_id.len() > 128 {
        return Err("语音请求标识无效，请重试。".to_string());
    }
    if input.pcm.len() < MIN_SAMPLES {
        return Err("录音时间太短，请按住说话至少四分之一秒。".to_string());
    }
    if input.pcm.len() > MAX_SAMPLES {
        return Err(format!("单次按住说话不能超过 {MAX_DURATION_SECONDS} 秒。"));
    }
    Ok(())
}

pub fn transcribe_ptt(
    input: PttTranscriptionInput,
    recognition_language: &str,
) -> Result<PttTranscription, String> {
    validate_ptt_input(&input)?;

    let worker_path = worker_executable_path()?;
    let model_root = resolve_model_root()?;
    let mut worker = Command::new(&worker_path)
        .arg("--model-root")
        .arg(&model_root)
        .arg("--backend")
        .arg("auto")
        .arg("--language")
        .arg(recognition_language)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("无法启动本地语音 Worker：{error}"))?;

    let mut stdin = worker
        .stdin
        .take()
        .ok_or_else(|| "本地语音 Worker 未提供输入管道。".to_string())?;
    write_worker_request(&mut stdin, &input.pcm)?;
    drop(stdin);

    let mut stdout = worker
        .stdout
        .take()
        .ok_or_else(|| "本地语音 Worker 未提供输出管道。".to_string())?;
    let started = Instant::now();
    loop {
        if worker
            .try_wait()
            .map_err(|error| format!("无法检查本地语音 Worker：{error}"))?
            .is_some()
        {
            break;
        }
        if started.elapsed() >= WORKER_TIMEOUT {
            let _ = worker.kill();
            let _ = worker.wait();
            return Err("本地语音转写超时，已停止 Worker；桌宠仍可继续使用文字聊天。".to_string());
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    let mut response_json = String::new();
    stdout
        .read_to_string(&mut response_json)
        .map_err(|error| format!("无法读取本地语音 Worker 结果：{error}"))?;
    let response: WorkerResponse = serde_json::from_str(&response_json)
        .map_err(|_| "本地语音 Worker 返回了无效结果。".to_string())?;
    if let Some(error) = response.error {
        return Err(format!("本地语音转写失败：{error}"));
    }
    let content = response.content.unwrap_or_default().trim().to_string();
    if content.is_empty() {
        return Err("没有识别到可用语音，请靠近麦克风后重试。".to_string());
    }
    if content.chars().count() > 16_000 {
        return Err("本地语音结果异常过长，已丢弃。".to_string());
    }

    Ok(PttTranscription {
        request_id: input.request_id,
        content,
        duration_ms: (input.pcm.len() as u64 * 1_000) / u64::from(SAMPLE_RATE_HZ),
        backend: response.backend.unwrap_or_else(|| "unknown".to_string()),
    })
}

fn write_worker_request(mut stdin: impl Write, pcm: &[i16]) -> Result<(), String> {
    let mut audio_bytes = Vec::with_capacity(pcm.len() * 2);
    for sample in pcm {
        audio_bytes.extend_from_slice(&sample.to_le_bytes());
    }
    stdin
        .write_all(&MAGIC)
        .and_then(|_| stdin.write_all(&VERSION.to_le_bytes()))
        .and_then(|_| stdin.write_all(&SAMPLE_RATE_HZ.to_le_bytes()))
        .and_then(|_| stdin.write_all(&(pcm.len() as u32).to_le_bytes()))
        .and_then(|_| stdin.write_all(&audio_bytes))
        .map_err(|error| format!("无法发送音频给本地语音 Worker：{error}"))?;
    stdin
        .flush()
        .map_err(|error| format!("无法完成音频发送：{error}"))
}

fn worker_executable_path() -> Result<PathBuf, String> {
    let current_exe =
        std::env::current_exe().map_err(|error| format!("无法定位桌宠程序目录：{error}"))?;
    let worker_name = if cfg!(windows) {
        "local-model-worker.exe"
    } else {
        "local-model-worker"
    };
    let worker_path = current_exe
        .parent()
        .map(|directory| directory.join(worker_name))
        .ok_or_else(|| "无法定位本地语音 Worker 目录。".to_string())?;
    if worker_path.is_file() {
        Ok(worker_path)
    } else {
        Err(
            "本地语音组件尚未构建。请在 src-tauri 目录执行 cargo build --bin local-model-worker。"
                .to_string(),
        )
    }
}

fn resolve_model_root() -> Result<PathBuf, String> {
    if let Some(root) = std::env::var_os(MODEL_ROOT_ENV).map(PathBuf::from) {
        return validate_model_root(root);
    }

    let mut candidates = Vec::new();
    // 与 embeddings 解析保持一致（D-008）：只认「可执行文件旁 models」与
    // 「数据目录 models」两个发布形态位置；历史版本回退到仓库内 `.tmp-p0-006`
    // 基准目录，打包分发后必然静默失效，已移除。
    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(dir) = current_exe.parent() {
            candidates.push(dir.join("models"));
        }
    }
    if let Ok(data_dir) = crate::storage::default_data_dir() {
        candidates.push(data_dir.join("models"));
    }
    candidates
        .into_iter()
        .find_map(|candidate| validate_model_root(candidate).ok())
        .ok_or_else(|| {
            format!(
                "找不到已验证的本地 Whisper 模型。请把模型放到「程序目录\\models」或「数据目录\\models」下\
                 （需含 whisper\\ggml-large-v3-turbo-q5_0.bin 与 whisper\\Release\\whisper.dll），\
                 或用环境变量 {MODEL_ROOT_ENV} 指定目录。"
            )
        })
}

fn validate_model_root(root: PathBuf) -> Result<PathBuf, String> {
    let model = root.join("whisper").join("ggml-large-v3-turbo-q5_0.bin");
    let cpu_library = root.join("whisper").join("Release").join("whisper.dll");
    if model.is_file() && cpu_library.is_file() {
        Ok(root)
    } else {
        Err("指定的本地模型目录不完整。".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ptt_input_requires_a_valid_identifier_and_duration() {
        let valid = PttTranscriptionInput {
            request_id: "voice-1".to_string(),
            pcm: vec![0; MIN_SAMPLES],
        };
        assert!(validate_ptt_input(&valid).is_ok());

        assert!(validate_ptt_input(&PttTranscriptionInput {
            request_id: String::new(),
            pcm: valid.pcm.clone(),
        })
        .is_err());
        assert!(validate_ptt_input(&PttTranscriptionInput {
            request_id: "voice-2".to_string(),
            pcm: vec![0; MIN_SAMPLES - 1],
        })
        .is_err());
        assert!(validate_ptt_input(&PttTranscriptionInput {
            request_id: "voice-3".to_string(),
            pcm: vec![0; MAX_SAMPLES + 1],
        })
        .is_err());
    }

    #[test]
    fn worker_protocol_writes_header_and_pcm_without_a_file() {
        let expected = vec![7_i16; MIN_SAMPLES];
        let mut request = Vec::new();
        write_worker_request(&mut request, &expected).expect("write request");
        assert_eq!(&request[..4], &MAGIC);
        assert_eq!(u16::from_le_bytes([request[4], request[5]]), VERSION);
        assert_eq!(
            u32::from_le_bytes([request[6], request[7], request[8], request[9]]),
            SAMPLE_RATE_HZ
        );
        assert_eq!(
            u32::from_le_bytes([request[10], request[11], request[12], request[13]]),
            expected.len() as u32
        );
        assert_eq!(request.len(), 14 + expected.len() * 2);
    }
}
