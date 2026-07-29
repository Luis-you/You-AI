use super::chat::{CallFinish, CallRecorder, CallStart, FailureCategory, StreamCancellation};
use crate::settings::ProviderAuthMode;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use futures_util::{
    future::{select, Either},
    StreamExt,
};
use reqwest::{StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fmt,
    sync::Arc,
    time::{Duration, Instant},
};

const PROVIDER: &str = "audio_chat_compatible";
const LOCAL_PROVIDER: &str = "local_cosyvoice";
const CAPABILITY: &str = "tts.synthesize";
const MAX_TTS_TEXT_CHARS: usize = 6_000;
const MAX_TTS_WAV_BYTES: usize = 20 * 1024 * 1024;
const MAX_TTS_RESPONSE_BYTES: usize = 28 * 1024 * 1024;
const MAX_ERROR_BODY_BYTES: usize = 4_096;
const MAX_ERROR_MESSAGE_CHARS: usize = 512;

#[derive(Debug, Clone)]
pub(crate) struct TtsRequest {
    pub(crate) model: String,
    pub(crate) text: String,
    pub(crate) voice: String,
}

impl TtsRequest {
    pub(crate) fn new(
        model: impl Into<String>,
        text: impl Into<String>,
        voice: impl Into<String>,
    ) -> Self {
        Self {
            model: model.into(),
            text: text.into(),
            voice: voice.into(),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct TtsResult {
    pub(crate) audio_base64: String,
    pub(crate) latency: Duration,
}

#[derive(Debug, Clone)]
pub(crate) struct TtsError {
    pub(crate) category: FailureCategory,
    pub(crate) message: String,
    http_status: Option<u16>,
}

impl TtsError {
    fn new(category: FailureCategory, message: impl Into<String>) -> Self {
        Self {
            category,
            message: message.into(),
            http_status: None,
        }
    }

    fn with_status(mut self, status: StatusCode) -> Self {
        self.http_status = Some(status.as_u16());
        self
    }
}

impl fmt::Display for TtsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for TtsError {}

pub(crate) struct MimoTtsAdapter {
    client: reqwest::Client,
    endpoint: Url,
    auth_mode: ProviderAuthMode,
    api_key: Option<String>,
    recorder: Arc<dyn CallRecorder>,
}

pub(crate) struct LocalCosyVoiceAdapter {
    client: reqwest::Client,
    endpoint: Url,
    recorder: Arc<dyn CallRecorder>,
}

#[derive(Debug, Clone)]
pub(crate) struct LocalTtsHealth {
    pub(crate) ready: bool,
    pub(crate) device: Option<String>,
    pub(crate) sample_rate: Option<u32>,
}

impl MimoTtsAdapter {
    pub(crate) fn new(
        base_url: &str,
        auth_mode: ProviderAuthMode,
        api_key: Option<String>,
        recorder: Arc<dyn CallRecorder>,
    ) -> Result<Self, TtsError> {
        Self::with_timeout(
            base_url,
            auth_mode,
            api_key,
            recorder,
            Duration::from_secs(90),
        )
    }

    fn with_timeout(
        base_url: &str,
        auth_mode: ProviderAuthMode,
        api_key: Option<String>,
        recorder: Arc<dyn CallRecorder>,
        request_timeout: Duration,
    ) -> Result<Self, TtsError> {
        let endpoint = tts_endpoint(base_url)?;
        if auth_mode != ProviderAuthMode::None
            && api_key.as_deref().is_none_or(|key| key.trim().is_empty())
        {
            return Err(TtsError::new(
                FailureCategory::Authentication,
                "Provider API Key 不能为空。",
            ));
        }
        if request_timeout.is_zero() {
            return Err(TtsError::new(
                FailureCategory::InvalidRequest,
                "TTS 请求超时必须大于零。",
            ));
        }

        let client = reqwest::Client::builder()
            .connect_timeout(request_timeout.min(Duration::from_secs(10)))
            .timeout(request_timeout)
            .build()
            .map_err(|error| {
                TtsError::new(
                    FailureCategory::Network,
                    format!("无法创建 TTS HTTP 客户端：{error}"),
                )
            })?;
        Ok(Self {
            client,
            endpoint,
            auth_mode,
            api_key,
            recorder,
        })
    }

    pub(crate) async fn synthesize(
        &self,
        request: TtsRequest,
        cancellation: StreamCancellation,
    ) -> Result<TtsResult, TtsError> {
        validate_request(&request)?;
        let call_id = self
            .recorder
            .begin(&CallStart {
                provider: PROVIDER,
                capability: CAPABILITY,
                model: request.model.clone(),
            })
            .map_err(storage_error)?;
        let started = Instant::now();
        let outcome = self.attempt(&request, &cancellation).await;
        let latency = started.elapsed();
        let finish = finish_record(&outcome, latency);
        self.recorder
            .finish(&call_id, &finish)
            .map_err(storage_error)?;

        outcome.map(|success| TtsResult {
            audio_base64: success.audio_base64,
            latency,
        })
    }

    async fn attempt(
        &self,
        request: &TtsRequest,
        cancellation: &StreamCancellation,
    ) -> Result<TtsSuccess, TtsError> {
        if cancellation.is_cancelled() {
            return Err(cancelled_error());
        }

        let messages = [MimoTtsMessage {
            role: "assistant",
            content: &request.text,
        }];
        let payload = MimoTtsRequest {
            model: &request.model,
            messages: &messages,
            audio: MimoAudioRequest {
                format: "wav",
                voice: &request.voice,
            },
            stream: false,
        };
        let request = self.client.post(self.endpoint.clone()).json(&payload);
        let request = match self.auth_mode {
            ProviderAuthMode::ApiKey => request.header(
                "api-key",
                self.api_key.as_deref().expect("validated api-key auth"),
            ),
            ProviderAuthMode::Bearer => {
                request.bearer_auth(self.api_key.as_deref().expect("validated bearer auth"))
            }
            ProviderAuthMode::None => request,
        };
        let send = request.send();
        let cancelled = std::pin::pin!(cancellation.cancelled());
        let send = std::pin::pin!(send);
        let response = match select(cancelled, send).await {
            Either::Left(_) => return Err(cancelled_error()),
            Either::Right((response, _)) => response.map_err(request_error)?,
        };

        let status = response.status();
        let body_limit = if status.is_success() {
            MAX_TTS_RESPONSE_BYTES
        } else {
            MAX_ERROR_BODY_BYTES
        };
        let body = read_bounded_body(response, cancellation, body_limit).await?;
        if !status.is_success() {
            return Err(status_error(status, &body));
        }

        parse_success_response(&body)
    }
}

impl LocalCosyVoiceAdapter {
    pub(crate) fn new(
        base_url: &str,
        recorder: Arc<dyn CallRecorder>,
    ) -> Result<Self, TtsError> {
        let endpoint = local_tts_endpoint(base_url)?;
        let client = reqwest::Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(90))
            .build()
            .map_err(|error| {
                TtsError::new(
                    FailureCategory::Network,
                    format!("无法创建本地 CosyVoice 客户端：{error}"),
                )
            })?;
        Ok(Self {
            client,
            endpoint,
            recorder,
        })
    }

    pub(crate) async fn synthesize(
        &self,
        request: TtsRequest,
        cancellation: StreamCancellation,
    ) -> Result<TtsResult, TtsError> {
        validate_local_request(&request)?;
        let call_id = self
            .recorder
            .begin(&CallStart {
                provider: LOCAL_PROVIDER,
                capability: CAPABILITY,
                model: "Fun-CosyVoice3-0.5B".to_string(),
            })
            .map_err(storage_error)?;
        let started = Instant::now();
        let outcome = self.attempt(&request, &cancellation).await;
        let latency = started.elapsed();
        self.recorder
            .finish(&call_id, &finish_record(&outcome, latency))
            .map_err(storage_error)?;
        outcome.map(|success| TtsResult {
            audio_base64: success.audio_base64,
            latency,
        })
    }

    pub(crate) async fn health(base_url: &str) -> Result<LocalTtsHealth, TtsError> {
        let endpoint = local_tts_health_endpoint(base_url)?;
        let response = reqwest::Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(8))
            .build()
            .map_err(local_health_error)?
            .get(endpoint)
            .send()
            .await
            .map_err(local_health_error)?;
        if !response.status().is_success() {
            return Err(TtsError::new(
                FailureCategory::Provider,
                format!("本地 CosyVoice 服务返回 HTTP {}。", response.status()),
            ));
        }
        let payload = response
            .json::<LocalTtsHealthResponse>()
            .await
            .map_err(|_| TtsError::new(FailureCategory::Protocol, "本地 CosyVoice 健康状态无法解析。"))?;
        Ok(LocalTtsHealth {
            ready: payload.ready,
            device: payload.device.filter(|value| !value.trim().is_empty()),
            sample_rate: payload.sample_rate,
        })
    }

    async fn attempt(
        &self,
        request: &TtsRequest,
        cancellation: &StreamCancellation,
    ) -> Result<TtsSuccess, TtsError> {
        if cancellation.is_cancelled() {
            return Err(cancelled_error());
        }
        let send = self
            .client
            .post(self.endpoint.clone())
            .json(&LocalTtsRequest { text: &request.text })
            .send();
        let cancelled = std::pin::pin!(cancellation.cancelled());
        let send = std::pin::pin!(send);
        let response = match select(cancelled, send).await {
            Either::Left(_) => return Err(cancelled_error()),
            Either::Right((response, _)) => response.map_err(request_error)?,
        };
        let status = response.status();
        let body_limit = if status.is_success() {
            MAX_TTS_WAV_BYTES
        } else {
            MAX_ERROR_BODY_BYTES
        };
        let body = read_bounded_body(response, cancellation, body_limit).await?;
        if !status.is_success() {
            return Err(status_error(status, &body));
        }
        validate_wav_bytes(&body)?;
        Ok(TtsSuccess {
            audio_base64: STANDARD.encode(body),
            usage: MimoTtsUsage {
                prompt_tokens: None,
                completion_tokens: None,
            },
        })
    }
}

#[derive(Serialize)]
struct LocalTtsRequest<'a> {
    text: &'a str,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LocalTtsHealthResponse {
    ready: bool,
    device: Option<String>,
    sample_rate: Option<u32>,
}

#[derive(Serialize)]
struct MimoTtsRequest<'a> {
    model: &'a str,
    messages: &'a [MimoTtsMessage<'a>],
    audio: MimoAudioRequest<'a>,
    stream: bool,
}

#[derive(Serialize)]
struct MimoTtsMessage<'a> {
    role: &'static str,
    content: &'a str,
}

#[derive(Serialize)]
struct MimoAudioRequest<'a> {
    format: &'static str,
    voice: &'a str,
}

#[derive(Deserialize)]
struct MimoTtsResponse {
    audio: Option<Value>,
    #[serde(default)]
    choices: Vec<MimoTtsChoice>,
    usage: Option<MimoTtsUsage>,
}

#[derive(Deserialize)]
struct MimoTtsChoice {
    message: Option<MimoTtsResponseMessage>,
    audio: Option<Value>,
}

#[derive(Deserialize)]
struct MimoTtsResponseMessage {
    audio: Option<Value>,
}

#[derive(Deserialize)]
struct MimoTtsUsage {
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
}

struct TtsSuccess {
    audio_base64: String,
    usage: MimoTtsUsage,
}

fn validate_request(request: &TtsRequest) -> Result<(), TtsError> {
    if request.model.trim().is_empty() {
        return Err(TtsError::new(
            FailureCategory::InvalidRequest,
            "TTS 模型不能为空。",
        ));
    }
    if request.text.trim().is_empty() {
        return Err(TtsError::new(
            FailureCategory::InvalidRequest,
            "TTS 文本不能为空。",
        ));
    }
    if request.text.chars().count() > MAX_TTS_TEXT_CHARS {
        return Err(TtsError::new(
            FailureCategory::InvalidRequest,
            format!("单次播报不能超过 {MAX_TTS_TEXT_CHARS} 个字符。"),
        ));
    }
    if request.voice.trim().is_empty() {
        return Err(TtsError::new(
            FailureCategory::InvalidRequest,
            "TTS 音色不能为空。",
        ));
    }
    Ok(())
}

fn validate_local_request(request: &TtsRequest) -> Result<(), TtsError> {
    if request.text.trim().is_empty() {
        return Err(TtsError::new(
            FailureCategory::InvalidRequest,
            "TTS 文本不能为空。",
        ));
    }
    if request.text.chars().count() > MAX_TTS_TEXT_CHARS {
        return Err(TtsError::new(
            FailureCategory::InvalidRequest,
            format!("单次播报不能超过 {MAX_TTS_TEXT_CHARS} 个字符。"),
        ));
    }
    Ok(())
}

fn tts_endpoint(base_url: &str) -> Result<Url, TtsError> {
    let base_url = crate::settings::normalize_provider_base_url(base_url)
        .map_err(|error| TtsError::new(FailureCategory::InvalidRequest, error))?;
    let base_url = format!("{base_url}/");
    let parsed = Url::parse(&base_url).map_err(|error| {
        TtsError::new(
            FailureCategory::InvalidRequest,
            format!("Provider Base URL 无效：{error}"),
        )
    })?;
    parsed.join("chat/completions").map_err(|error| {
        TtsError::new(
            FailureCategory::InvalidRequest,
            format!("无法构造 TTS 端点：{error}"),
        )
    })
}

fn local_tts_endpoint(base_url: &str) -> Result<Url, TtsError> {
    local_tts_base_url(base_url)?.join("v1/tts").map_err(|error| {
        TtsError::new(
            FailureCategory::InvalidRequest,
            format!("无法构造本地 CosyVoice 端点：{error}"),
        )
    })
}

fn local_tts_health_endpoint(base_url: &str) -> Result<Url, TtsError> {
    local_tts_base_url(base_url)?.join("health").map_err(|error| {
        TtsError::new(
            FailureCategory::InvalidRequest,
            format!("无法构造本地 CosyVoice 健康端点：{error}"),
        )
    })
}

fn local_tts_base_url(base_url: &str) -> Result<Url, TtsError> {
    let base_url = base_url.trim().trim_end_matches('/');
    let url = Url::parse(&format!("{base_url}/")).map_err(|error| {
        TtsError::new(
            FailureCategory::InvalidRequest,
            format!("本地 CosyVoice 地址无效：{error}"),
        )
    })?;
    let loopback = matches!(url.host_str(), Some("127.0.0.1") | Some("localhost") | Some("::1"));
    if url.scheme() != "http" || !loopback || url.query().is_some() || url.fragment().is_some() {
        return Err(TtsError::new(
            FailureCategory::InvalidRequest,
            "本地 CosyVoice 只能使用 HTTP 回环地址。",
        ));
    }
    Ok(url)
}

async fn read_bounded_body(
    response: reqwest::Response,
    cancellation: &StreamCancellation,
    limit: usize,
) -> Result<Vec<u8>, TtsError> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(TtsError::new(
            FailureCategory::Protocol,
            "TTS 响应超过本地内存上限。",
        ));
    }

    let mut stream = response.bytes_stream();
    let mut body = Vec::new();
    loop {
        let cancelled = std::pin::pin!(cancellation.cancelled());
        let next_chunk = std::pin::pin!(stream.next());
        let chunk = match select(cancelled, next_chunk).await {
            Either::Left(_) => return Err(cancelled_error()),
            Either::Right((chunk, _)) => chunk,
        };
        let Some(chunk) = chunk else {
            return Ok(body);
        };
        let chunk = chunk.map_err(request_error)?;
        if body.len().saturating_add(chunk.len()) > limit {
            return Err(TtsError::new(
                FailureCategory::Protocol,
                "TTS 响应超过本地内存上限。",
            ));
        }
        body.extend_from_slice(&chunk);
    }
}

fn parse_success_response(body: &[u8]) -> Result<TtsSuccess, TtsError> {
    let response = serde_json::from_slice::<MimoTtsResponse>(body).map_err(|error| {
        TtsError::new(
            FailureCategory::Protocol,
            format!("TTS JSON 响应无法解析：{error}"),
        )
    })?;
    let audio = response.audio.as_ref().or_else(|| {
        response.choices.iter().find_map(|choice| {
            choice
                .message
                .as_ref()
                .and_then(|message| message.audio.as_ref())
                .or(choice.audio.as_ref())
        })
    });
    let encoded = audio
        .and_then(|audio| extract_audio_string(audio, 0))
        .ok_or_else(|| {
            TtsError::new(
                FailureCategory::NoContent,
                "TTS 返回 HTTP 200，但没有 WAV 音频。",
            )
            .with_status(StatusCode::OK)
        })?;
    let audio_base64 = validate_wav_base64(encoded)?;
    Ok(TtsSuccess {
        audio_base64,
        usage: response.usage.unwrap_or(MimoTtsUsage {
            prompt_tokens: None,
            completion_tokens: None,
        }),
    })
}

fn extract_audio_string(value: &Value, depth: usize) -> Option<&str> {
    if depth > 4 {
        return None;
    }
    match value {
        Value::String(value) => Some(value),
        Value::Object(object) => ["data", "audio", "content"].into_iter().find_map(|field| {
            object
                .get(field)
                .and_then(|value| extract_audio_string(value, depth + 1))
        }),
        _ => None,
    }
}

fn validate_wav_base64(value: &str) -> Result<String, TtsError> {
    let value = value.trim();
    let encoded = if value.starts_with("data:") {
        let (metadata, data) = value.split_once(',').ok_or_else(|| {
            TtsError::new(FailureCategory::Protocol, "TTS 音频 data URI 格式无效。")
        })?;
        if !metadata.to_ascii_lowercase().contains(";base64") {
            return Err(TtsError::new(
                FailureCategory::Protocol,
                "TTS 音频 data URI 不是 Base64。",
            ));
        }
        data.trim()
    } else {
        value
    };
    let max_encoded_len = MAX_TTS_WAV_BYTES.div_ceil(3) * 4;
    if encoded.is_empty() || encoded.len() > max_encoded_len {
        return Err(TtsError::new(
            FailureCategory::Protocol,
            "TTS WAV 数据为空或超过本地内存上限。",
        ));
    }
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|_| TtsError::new(FailureCategory::Protocol, "TTS WAV Base64 数据无效。"))?;
    validate_wav_bytes(&bytes)?;
    Ok(encoded.to_string())
}

fn validate_wav_bytes(bytes: &[u8]) -> Result<(), TtsError> {
    if bytes.len() > MAX_TTS_WAV_BYTES {
        return Err(TtsError::new(
            FailureCategory::Protocol,
            "TTS WAV 数据超过本地内存上限。",
        ));
    }
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(TtsError::new(
            FailureCategory::Protocol,
            "TTS 返回的音频不是有效 WAV 容器。",
        ));
    }
    Ok(())
}

fn status_error(status: StatusCode, body: &[u8]) -> TtsError {
    let category = match status.as_u16() {
        400 => FailureCategory::InvalidRequest,
        401 | 403 => FailureCategory::Authentication,
        408 => FailureCategory::Timeout,
        429 => FailureCategory::RateLimited,
        500..=599 => FailureCategory::Server,
        _ => FailureCategory::Provider,
    };
    let provider_message = serde_json::from_slice::<ProviderErrorEnvelope>(body)
        .ok()
        .and_then(|body| body.error)
        .and_then(|error| error.message)
        .filter(|message| !message.trim().is_empty())
        .map(|message| truncate(&message));
    let message = provider_message.unwrap_or_else(|| format!("TTS Provider 返回 HTTP {status}。"));
    TtsError::new(category, message).with_status(status)
}

#[derive(Deserialize)]
struct ProviderErrorEnvelope {
    error: Option<ProviderErrorBody>,
}

#[derive(Deserialize)]
struct ProviderErrorBody {
    message: Option<String>,
}

fn request_error(error: reqwest::Error) -> TtsError {
    if error.is_timeout() {
        TtsError::new(FailureCategory::Timeout, "TTS Provider 请求超时。")
    } else {
        TtsError::new(
            FailureCategory::Network,
            format!("TTS Provider 网络请求失败：{error}"),
        )
    }
}

fn local_health_error(error: reqwest::Error) -> TtsError {
    if error.is_timeout() {
        TtsError::new(
            FailureCategory::Timeout,
            "本地 CosyVoice 健康检查超时；请确认服务已启动。",
        )
    } else {
        TtsError::new(
            FailureCategory::Network,
            format!("无法连接本地 CosyVoice 服务：{error}"),
        )
    }
}

fn cancelled_error() -> TtsError {
    TtsError::new(FailureCategory::Cancelled, "TTS 请求已取消。")
}

fn storage_error(message: String) -> TtsError {
    TtsError::new(
        FailureCategory::Storage,
        format!("TTS 调用记录写入失败：{}", truncate(&message)),
    )
}

fn truncate(message: &str) -> String {
    message.chars().take(MAX_ERROR_MESSAGE_CHARS).collect()
}

fn finish_record(outcome: &Result<TtsSuccess, TtsError>, latency: Duration) -> CallFinish {
    match outcome {
        Ok(success) => CallFinish {
            status: "completed",
            latency_ms: duration_millis(latency),
            prompt_tokens: success.usage.prompt_tokens,
            completion_tokens: success.usage.completion_tokens,
            attempt_count: 1,
            http_status: Some(200),
            failure_category: None,
        },
        Err(error) => CallFinish {
            status: if error.category == FailureCategory::Cancelled {
                "cancelled"
            } else {
                "failed"
            },
            latency_ms: duration_millis(latency),
            prompt_tokens: None,
            completion_tokens: None,
            attempt_count: 1,
            http_status: error.http_status,
            failure_category: Some(error.category),
        },
    }
}

fn duration_millis(duration: Duration) -> u64 {
    duration.as_millis().min(u128::from(u64::MAX)) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        future::Future,
        io::{Read, Write},
        net::TcpListener,
        sync::Mutex,
        thread,
    };

    #[derive(Clone)]
    struct ResponsePart {
        delay: Duration,
        bytes: Vec<u8>,
    }

    struct MockServer {
        base_url: String,
        requests: Arc<Mutex<Vec<String>>>,
    }

    impl MockServer {
        fn start(responses: Vec<Vec<ResponsePart>>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
            let address = listener.local_addr().expect("mock server address");
            let requests = Arc::new(Mutex::new(Vec::new()));
            let captured = Arc::clone(&requests);
            thread::spawn(move || {
                for parts in responses {
                    let Ok((mut socket, _)) = listener.accept() else {
                        return;
                    };
                    let _ = socket.set_read_timeout(Some(Duration::from_secs(1)));
                    let request = read_request(&mut socket);
                    captured
                        .lock()
                        .expect("captured requests")
                        .push(String::from_utf8_lossy(&request).into_owned());
                    for part in parts {
                        thread::sleep(part.delay);
                        if socket.write_all(&part.bytes).is_err() {
                            break;
                        }
                        let _ = socket.flush();
                    }
                }
            });
            Self {
                base_url: format!("http://{address}/v1"),
                requests,
            }
        }

        fn first_request(&self) -> String {
            self.requests
                .lock()
                .expect("requests")
                .first()
                .cloned()
                .expect("first request")
        }
    }

    #[derive(Default)]
    struct MemoryRecorder {
        starts: Mutex<Vec<CallStart>>,
        finishes: Mutex<Vec<CallFinish>>,
    }

    impl CallRecorder for MemoryRecorder {
        fn begin(&self, start: &CallStart) -> Result<String, String> {
            self.starts.lock().expect("starts").push(start.clone());
            Ok("call-1".to_string())
        }

        fn finish(&self, _id: &str, finish: &CallFinish) -> Result<(), String> {
            self.finishes.lock().expect("finishes").push(finish.clone());
            Ok(())
        }
    }

    #[test]
    fn synthesizes_wav_and_records_only_metrics() {
        run_async(async {
            let audio = STANDARD.encode(test_wav());
            let body = format!(
                r#"{{"choices":[{{"message":{{"audio":{{"data":"{audio}"}}}}}}],"usage":{{"prompt_tokens":7,"completion_tokens":3}}}}"#
            );
            let server = MockServer::start(vec![vec![response(200, &body)]]);
            let recorder = Arc::new(MemoryRecorder::default());
            let adapter = MimoTtsAdapter::with_timeout(
                &server.base_url,
                ProviderAuthMode::ApiKey,
                Some("test-key".to_string()),
                recorder.clone(),
                Duration::from_secs(2),
            )
            .expect("create adapter");

            let result = adapter
                .synthesize(
                    TtsRequest::new("mimo-v2.5-tts", "测试播报", "冰糖"),
                    StreamCancellation::default(),
                )
                .await
                .expect("synthesize wav");

            assert_eq!(
                STANDARD.decode(result.audio_base64).expect("decode"),
                test_wav()
            );
            let start = recorder.starts.lock().expect("starts")[0].clone();
            assert_eq!(start.capability, CAPABILITY);
            assert_eq!(start.model, "mimo-v2.5-tts");
            let finish = recorder.finishes.lock().expect("finishes")[0].clone();
            assert_eq!(finish.status, "completed");
            assert_eq!(finish.prompt_tokens, Some(7));
            assert_eq!(finish.completion_tokens, Some(3));
            let request = server.first_request();
            assert!(request.to_ascii_lowercase().contains("api-key: test-key"));
            let body = request.split("\r\n\r\n").nth(1).unwrap_or_default();
            assert!(body.contains(r#""model":"mimo-v2.5-tts""#));
            assert!(body.contains(r#""role":"assistant""#));
            assert!(body.contains(r#""format":"wav""#));
            assert!(body.contains(r#""voice":"冰糖""#));
            assert!(body.contains(r#""stream":false"#));
            assert!(!body.contains("test-key"));
        });
    }

    #[test]
    fn accepts_documented_audio_locations_and_data_uri() {
        let audio = STANDARD.encode(test_wav());
        let cases = [
            format!(r#"{{"audio":"{audio}"}}"#),
            format!(r#"{{"choices":[{{"audio":{{"content":"{audio}"}}}}]}}"#),
            format!(r#"{{"choices":[{{"message":{{"audio":"data:audio/wav;base64,{audio}"}}}}]}}"#),
        ];

        for body in cases {
            let result = parse_success_response(body.as_bytes()).expect("supported audio shape");
            assert_eq!(result.audio_base64, audio);
        }
    }

    #[test]
    fn cancellation_closes_pending_response_and_is_recorded() {
        run_async(async {
            let server = MockServer::start(vec![vec![
                response_headers(200, None),
                ResponsePart {
                    delay: Duration::from_secs(1),
                    bytes: b"{}".to_vec(),
                },
            ]]);
            let recorder = Arc::new(MemoryRecorder::default());
            let adapter = MimoTtsAdapter::with_timeout(
                &server.base_url,
                ProviderAuthMode::ApiKey,
                Some("test-key".to_string()),
                recorder.clone(),
                Duration::from_secs(2),
            )
            .expect("create adapter");
            let cancellation = StreamCancellation::default();
            let cancel_from_task = cancellation.clone();
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(30));
                cancel_from_task.cancel();
            });

            let error = adapter
                .synthesize(
                    TtsRequest::new("mimo-v2.5-tts", "cancel me", "冰糖"),
                    cancellation,
                )
                .await
                .expect_err("synthesis must be cancelled");

            assert_eq!(error.category, FailureCategory::Cancelled);
            let finish = recorder.finishes.lock().expect("finishes")[0].clone();
            assert_eq!(finish.status, "cancelled");
            assert_eq!(finish.failure_category, Some(FailureCategory::Cancelled));
        });
    }

    #[test]
    fn rejects_non_wav_audio() {
        let encoded = STANDARD.encode(b"not a wav");
        let error = validate_wav_base64(&encoded).expect_err("invalid container");
        assert_eq!(error.category, FailureCategory::Protocol);
    }

    fn run_async(future: impl Future<Output = ()>) {
        tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()
            .expect("build test runtime")
            .block_on(future);
    }

    fn read_request(socket: &mut std::net::TcpStream) -> Vec<u8> {
        let mut request = Vec::new();
        let mut buffer = [0_u8; 4_096];
        loop {
            let read = socket.read(&mut buffer).unwrap_or(0);
            if read == 0 {
                break;
            }
            request.extend_from_slice(&buffer[..read]);
            let Some(header_end) = find_bytes(&request, b"\r\n\r\n") else {
                continue;
            };
            let content_length = String::from_utf8_lossy(&request[..header_end])
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().ok())
                        .flatten()
                })
                .unwrap_or(0);
            if request.len() >= header_end + 4 + content_length {
                break;
            }
        }
        request
    }

    fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack
            .windows(needle.len())
            .position(|window| window == needle)
    }

    fn response(status: u16, body: &str) -> ResponsePart {
        let mut bytes = response_headers(status, Some(body.len())).bytes;
        bytes.extend_from_slice(body.as_bytes());
        ResponsePart {
            delay: Duration::ZERO,
            bytes,
        }
    }

    fn response_headers(status: u16, content_length: Option<usize>) -> ResponsePart {
        let reason = if status == 200 { "OK" } else { "Error" };
        let mut response = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nConnection: close\r\n"
        );
        if let Some(content_length) = content_length {
            response.push_str(&format!("Content-Length: {content_length}\r\n"));
        }
        response.push_str("\r\n");
        ResponsePart {
            delay: Duration::ZERO,
            bytes: response.into_bytes(),
        }
    }

    fn test_wav() -> Vec<u8> {
        let mut wav = b"RIFF".to_vec();
        wav.extend_from_slice(&36_u32.to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&16_000_u32.to_le_bytes());
        wav.extend_from_slice(&32_000_u32.to_le_bytes());
        wav.extend_from_slice(&2_u16.to_le_bytes());
        wav.extend_from_slice(&16_u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&0_u32.to_le_bytes());
        wav
    }
}
