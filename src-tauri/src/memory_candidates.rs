use crate::{
    provider::chat::{CallFinish, CallRecorder, CallStart, FailureCategory},
    settings::ProviderAuthMode,
    storage::{memory::MemoryCandidateAudit, memory::NewMemory, Storage},
};
use reqwest::{StatusCode, Url};
use serde::{Deserialize, Serialize};
use std::{sync::Arc, time::Instant};

const MAX_SOURCE_CHARS: usize = 6_000;
const MAX_CANDIDATES_PER_TURN: usize = 2;
const MAX_RESPONSE_BYTES: usize = 32 * 1024;
const MIN_CONFIDENCE: f64 = 0.85;
const MIN_IMPORTANCE: f64 = 0.40;
const MEMORY_EXTRACTION_MAX_TOKENS: u16 = 1_024;
const SYSTEM_PROMPT: &str = "你是长期记忆候选提取器。只依据用户消息中明确表达、且可能长期稳定的偏好、项目事实、工作流或关系信息生成候选。不要从助手内容、推测、问题、一次性状态或敏感信息生成候选。每个候选必须包含用户原文中的连续精确证据。最多返回 2 个候选；没有合格候选时返回空数组。只输出 JSON，不要 Markdown：{\"candidates\":[{\"type\":\"semantic|procedural|relationship\",\"subject\":\"简短主题\",\"content\":\"可独立理解的事实\",\"confidence\":0.0,\"importance\":0.0,\"evidence\":\"用户原文连续片段\"}] }";

#[derive(Debug, Clone)]
pub(crate) struct CompletedTurnMemorySource {
    pub(crate) conversation_id: String,
    pub(crate) user_message_id: String,
    pub(crate) assistant_message_id: String,
    pub(crate) user_content: String,
}

#[derive(Debug, Clone)]
pub(crate) struct MemoryExtractionConfig {
    pub(crate) base_url: String,
    pub(crate) model: String,
    pub(crate) auth_mode: ProviderAuthMode,
    pub(crate) api_key: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct ExtractedCandidate {
    #[serde(rename = "type")]
    memory_type: String,
    subject: String,
    content: String,
    confidence: f64,
    importance: f64,
    evidence: String,
}

#[derive(Debug, Deserialize)]
struct ExtractionPayload {
    candidates: Vec<ExtractedCandidate>,
}

#[derive(Debug, Deserialize)]
struct ExtractionResponse {
    choices: Vec<ExtractionChoice>,
    usage: Option<ExtractionUsage>,
}

#[derive(Debug, Deserialize)]
struct ExtractionChoice {
    message: ExtractionMessage,
}

#[derive(Debug, Deserialize)]
struct ExtractionMessage {
    content: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ExtractionUsage {
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
}

#[derive(Serialize)]
struct ExtractionRequest<'a> {
    model: &'a str,
    messages: [ExtractionRequestMessage<'a>; 2],
    temperature: f32,
    max_tokens: u16,
    stream: bool,
}

#[derive(Serialize)]
struct ExtractionRequestMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Debug)]
struct ExtractionFailure {
    category: FailureCategory,
    http_status: Option<u16>,
}

#[derive(Debug)]
struct ExtractionSuccess {
    candidates: Vec<ExtractedCandidate>,
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
}

pub(crate) async fn process_completed_turn(
    storage: Arc<Storage>,
    config: Option<MemoryExtractionConfig>,
    source: CompletedTurnMemorySource,
) {
    if let Some((decision, reason_code)) = source_rejection(&source.user_content) {
        let _ = storage.record_memory_candidate_audit(candidate_audit(
            &source,
            decision,
            reason_code,
            "local_rule",
        ));
        return;
    }

    let Some(config) = config else {
        let _ = storage.record_memory_candidate_audit(candidate_audit(
            &source,
            "failed",
            "provider_configuration_failed",
            "openai_compatible",
        ));
        return;
    };

    let recorder: Arc<dyn CallRecorder> = storage.clone();
    let extractor = match OpenAiMemoryExtractor::new(config, recorder) {
        Ok(extractor) => extractor,
        Err(()) => {
            let _ = storage.record_memory_candidate_audit(candidate_audit(
                &source,
                "failed",
                "provider_configuration_failed",
                "openai_compatible",
            ));
            return;
        }
    };

    let outcome = extractor.extract(&source.user_content).await;
    let Ok(outcome) = outcome else {
        let _ = storage.record_memory_candidate_audit(candidate_audit(
            &source,
            "failed",
            "provider_request_failed",
            "openai_compatible",
        ));
        return;
    };

    if outcome.candidates.is_empty() {
        let _ = storage.record_memory_candidate_audit(candidate_audit(
            &source,
            "rejected_policy",
            "no_candidate",
            "openai_compatible",
        ));
        return;
    }

    for candidate in outcome.candidates {
        match candidate_to_memory(&source, &candidate) {
            Ok(memory) => match storage.has_active_memory_duplicate(&memory) {
                Ok(true) => {
                    let _ = storage.record_memory_candidate_audit(candidate_audit(
                        &source,
                        "rejected_duplicate",
                        "duplicate",
                        "openai_compatible",
                    ));
                }
                Ok(false) => {
                    let audit =
                        candidate_audit(&source, "accepted", "accepted", "openai_compatible");
                    if storage
                        .create_memory_with_candidate_audit(memory, audit)
                        .is_err()
                    {
                        let _ = storage.record_memory_candidate_audit(candidate_audit(
                            &source,
                            "failed",
                            "storage_write_failed",
                            "openai_compatible",
                        ));
                    }
                }
                Err(_) => {
                    let _ = storage.record_memory_candidate_audit(candidate_audit(
                        &source,
                        "failed",
                        "storage_check_failed",
                        "openai_compatible",
                    ));
                }
            },
            Err((decision, reason_code)) => {
                let _ = storage.record_memory_candidate_audit(candidate_audit(
                    &source,
                    decision,
                    reason_code,
                    "openai_compatible",
                ));
            }
        }
    }
}

fn candidate_audit<'a>(
    source: &'a CompletedTurnMemorySource,
    decision: &'a str,
    reason_code: &'a str,
    extractor: &'a str,
) -> MemoryCandidateAudit<'a> {
    MemoryCandidateAudit {
        conversation_id: &source.conversation_id,
        source_user_message_id: &source.user_message_id,
        source_assistant_message_id: &source.assistant_message_id,
        decision,
        reason_code,
        extractor,
    }
}

fn source_rejection(content: &str) -> Option<(&'static str, &'static str)> {
    if content.chars().count() > MAX_SOURCE_CHARS {
        return Some(("rejected_policy", "source_too_long"));
    }
    if contains_explicit_private_instruction(content) {
        return Some(("rejected_policy", "explicit_private"));
    }
    contains_sensitive_content(content).then_some(("rejected_sensitive", "sensitive_source"))
}

fn candidate_to_memory<'a>(
    source: &'a CompletedTurnMemorySource,
    candidate: &'a ExtractedCandidate,
) -> Result<NewMemory<'a>, (&'static str, &'static str)> {
    if !matches!(
        candidate.memory_type.as_str(),
        "semantic" | "procedural" | "relationship"
    ) {
        return Err(("rejected_policy", "candidate_not_durable"));
    }
    if candidate.subject.trim().is_empty()
        || candidate.subject.chars().count() > 256
        || candidate.content.trim().is_empty()
        || candidate.content.chars().count() > 8_000
    {
        return Err(("rejected_invalid", "candidate_invalid"));
    }
    if !(candidate.confidence.is_finite() && candidate.confidence >= MIN_CONFIDENCE)
        || !(candidate.importance.is_finite() && candidate.importance >= MIN_IMPORTANCE)
    {
        return Err(("rejected_policy", "candidate_low_confidence"));
    }
    let evidence = candidate.evidence.trim();
    if evidence.chars().count() < 4
        || evidence.chars().count() > 512
        || !source.user_content.contains(evidence)
    {
        return Err(("rejected_invalid", "candidate_not_explicit"));
    }
    if contains_explicit_private_instruction(&candidate.content)
        || contains_sensitive_content(&candidate.subject)
        || contains_sensitive_content(&candidate.content)
        || contains_sensitive_content(evidence)
    {
        return Err(("rejected_sensitive", "sensitive_candidate"));
    }

    Ok(NewMemory {
        memory_type: &candidate.memory_type,
        content: &candidate.content,
        subject: &candidate.subject,
        source_event_id: Some(&source.user_message_id),
        confidence: candidate.confidence,
        importance: candidate.importance,
        sensitivity: "normal",
        valid_from: None,
        valid_to: None,
    })
}

fn contains_explicit_private_instruction(value: &str) -> bool {
    let normalized = value.to_lowercase();
    [
        "不要记住",
        "别记住",
        "请勿记录",
        "不要记录",
        "不要保存",
        "仅限本次",
        "这是私密",
        "this is private",
        "do not remember",
        "do not save",
    ]
    .iter()
    .any(|phrase| normalized.contains(phrase))
}

fn contains_sensitive_content(value: &str) -> bool {
    let normalized = value.to_lowercase();
    let sensitive_terms = [
        "密码",
        "口令",
        "验证码",
        "动态码",
        "私钥",
        "密钥",
        "api key",
        "access token",
        "secret key",
        "private key",
        "password",
        "verification code",
        "one-time password",
        " otp ",
        "2fa",
        "cvv",
        "银行卡",
        "信用卡",
        "支付密码",
        "支付码",
    ];

    sensitive_terms.iter().any(|term| normalized.contains(term))
        || contains_key_like_token(&normalized)
        || contains_card_like_number(value)
}

fn contains_key_like_token(value: &str) -> bool {
    value.split_whitespace().any(|token| {
        let token = token
            .trim_matches(|character: char| !character.is_ascii_alphanumeric() && character != '-');
        (token.starts_with("sk-") || token.starts_with("pk-"))
            && token.len() >= 20
            && token
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '-')
    }) || value.contains("-----begin")
}

fn contains_card_like_number(value: &str) -> bool {
    let mut digit_count = 0;
    for character in value.chars() {
        if character.is_ascii_digit() {
            digit_count += 1;
        } else if (character == ' ' || character == '-') && digit_count > 0 {
            continue;
        } else {
            if (13..=19).contains(&digit_count) {
                return true;
            }
            digit_count = 0;
        }
    }
    (13..=19).contains(&digit_count)
}

struct OpenAiMemoryExtractor {
    client: reqwest::Client,
    endpoint: Url,
    model: String,
    auth_mode: ProviderAuthMode,
    api_key: Option<String>,
    recorder: Arc<dyn CallRecorder>,
}

impl OpenAiMemoryExtractor {
    fn new(config: MemoryExtractionConfig, recorder: Arc<dyn CallRecorder>) -> Result<Self, ()> {
        if config.model.trim().is_empty()
            || (config.auth_mode != ProviderAuthMode::None
                && config
                    .api_key
                    .as_deref()
                    .is_none_or(|key| key.trim().is_empty()))
        {
            return Err(());
        }
        let endpoint = Url::parse(&format!(
            "{}/chat/completions",
            config.base_url.trim_end_matches('/')
        ))
        .map_err(|_| ())?;
        if !matches!(endpoint.scheme(), "https" | "http") {
            return Err(());
        }
        let client = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .timeout(std::time::Duration::from_secs(45))
            .build()
            .map_err(|_| ())?;
        Ok(Self {
            client,
            endpoint,
            model: config.model,
            auth_mode: config.auth_mode,
            api_key: config.api_key,
            recorder,
        })
    }

    async fn extract(&self, user_content: &str) -> Result<ExtractionSuccess, ExtractionFailure> {
        let call_id = self
            .recorder
            .begin(&CallStart {
                provider: "openai_compatible",
                capability: "memory.extract",
                model: self.model.clone(),
            })
            .map_err(|_| ExtractionFailure {
                category: FailureCategory::Storage,
                http_status: None,
            })?;
        let started = Instant::now();
        let outcome = self.send_request(user_content).await;
        let finish = match &outcome {
            Ok(success) => CallFinish {
                status: "completed",
                latency_ms: started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
                prompt_tokens: success.prompt_tokens,
                completion_tokens: success.completion_tokens,
                attempt_count: 1,
                http_status: Some(200),
                failure_category: None,
            },
            Err(failure) => CallFinish {
                status: "failed",
                latency_ms: started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
                prompt_tokens: None,
                completion_tokens: None,
                attempt_count: 1,
                http_status: failure.http_status,
                failure_category: Some(failure.category),
            },
        };
        self.recorder
            .finish(&call_id, &finish)
            .map_err(|_| ExtractionFailure {
                category: FailureCategory::Storage,
                http_status: None,
            })?;
        outcome
    }

    async fn send_request(
        &self,
        user_content: &str,
    ) -> Result<ExtractionSuccess, ExtractionFailure> {
        let request = ExtractionRequest {
            model: &self.model,
            messages: [
                ExtractionRequestMessage {
                    role: "system",
                    content: SYSTEM_PROMPT,
                },
                ExtractionRequestMessage {
                    role: "user",
                    content: user_content,
                },
            ],
            temperature: 0.0,
            max_tokens: MEMORY_EXTRACTION_MAX_TOKENS,
            stream: false,
        };
        let request = self.client.post(self.endpoint.clone()).json(&request);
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
        let response = request.send().await.map_err(request_failure)?;
        let status = response.status();
        if !status.is_success() {
            return Err(status_failure(status));
        }
        let bytes = response.bytes().await.map_err(request_failure)?;
        if bytes.len() > MAX_RESPONSE_BYTES {
            return Err(ExtractionFailure {
                category: FailureCategory::Protocol,
                http_status: Some(status.as_u16()),
            });
        }
        parse_extraction_response(&bytes, status)
    }
}

fn parse_extraction_response(
    bytes: &[u8],
    status: StatusCode,
) -> Result<ExtractionSuccess, ExtractionFailure> {
    let response: ExtractionResponse =
        serde_json::from_slice(bytes).map_err(|_| ExtractionFailure {
            category: FailureCategory::Protocol,
            http_status: Some(status.as_u16()),
        })?;
    let content = response
        .choices
        .first()
        .and_then(|choice| choice.message.content.as_deref())
        .ok_or(ExtractionFailure {
            category: FailureCategory::Protocol,
            http_status: Some(status.as_u16()),
        })?;
    let payload: ExtractionPayload =
        serde_json::from_str(content).map_err(|_| ExtractionFailure {
            category: FailureCategory::Protocol,
            http_status: Some(status.as_u16()),
        })?;
    if payload.candidates.len() > MAX_CANDIDATES_PER_TURN {
        return Err(ExtractionFailure {
            category: FailureCategory::Protocol,
            http_status: Some(status.as_u16()),
        });
    }
    Ok(ExtractionSuccess {
        candidates: payload.candidates,
        prompt_tokens: response
            .usage
            .as_ref()
            .and_then(|usage| usage.prompt_tokens),
        completion_tokens: response
            .usage
            .as_ref()
            .and_then(|usage| usage.completion_tokens),
    })
}

fn request_failure(error: reqwest::Error) -> ExtractionFailure {
    ExtractionFailure {
        category: if error.is_timeout() {
            FailureCategory::Timeout
        } else {
            FailureCategory::Network
        },
        http_status: None,
    }
}

fn status_failure(status: StatusCode) -> ExtractionFailure {
    let category = match status.as_u16() {
        401 | 403 => FailureCategory::Authentication,
        400..=499 if status.as_u16() == 429 => FailureCategory::RateLimited,
        400..=499 => FailureCategory::InvalidRequest,
        500..=599 => FailureCategory::Server,
        _ => FailureCategory::Provider,
    };
    ExtractionFailure {
        category,
        http_status: Some(status.as_u16()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        future::Future,
        io::{Read, Write},
        net::TcpListener,
        path::PathBuf,
        sync::Mutex,
        thread,
    };

    struct MockServer {
        base_url: String,
        requests: Arc<Mutex<Vec<String>>>,
    }

    impl MockServer {
        fn start(body: String) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
            let address = listener.local_addr().expect("mock server address");
            let requests = Arc::new(Mutex::new(Vec::new()));
            let captured = Arc::clone(&requests);
            thread::spawn(move || {
                let Ok((mut socket, _)) = listener.accept() else {
                    return;
                };
                let _ = socket.set_read_timeout(Some(std::time::Duration::from_secs(1)));
                let request = read_request(&mut socket);
                captured
                    .lock()
                    .expect("captured requests")
                    .push(String::from_utf8_lossy(&request).into_owned());
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(response.as_bytes());
                let _ = socket.flush();
            });
            Self {
                base_url: format!("http://{address}/v1"),
                requests,
            }
        }

        fn first_request(&self) -> String {
            self.requests
                .lock()
                .expect("captured requests")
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
            let mut starts = self.starts.lock().expect("starts");
            starts.push(start.clone());
            Ok(format!("call-{}", starts.len()))
        }

        fn finish(&self, _id: &str, finish: &CallFinish) -> Result<(), String> {
            self.finishes.lock().expect("finishes").push(finish.clone());
            Ok(())
        }
    }

    #[test]
    fn sensitive_or_private_source_is_rejected_locally() {
        assert_eq!(
            source_rejection("我的密码是 not-for-memory"),
            Some(("rejected_sensitive", "sensitive_source"))
        );
        assert_eq!(
            source_rejection("这件事不要记住。"),
            Some(("rejected_policy", "explicit_private"))
        );
        assert!(source_rejection("我喜欢简洁的中文回复。").is_none());
    }

    #[test]
    fn candidate_requires_direct_user_evidence_and_strict_thresholds() {
        let source = CompletedTurnMemorySource {
            conversation_id: "conversation".to_string(),
            user_message_id: "user".to_string(),
            assistant_message_id: "assistant".to_string(),
            user_content: "我长期偏好简洁直接的中文回复。".to_string(),
        };
        let candidate = ExtractedCandidate {
            memory_type: "semantic".to_string(),
            subject: "回复风格".to_string(),
            content: "用户偏好简洁直接的中文回复。".to_string(),
            confidence: 0.9,
            importance: 0.6,
            evidence: "长期偏好简洁直接的中文回复".to_string(),
        };
        assert!(candidate_to_memory(&source, &candidate).is_ok());

        let unsupported = ExtractedCandidate {
            evidence: "模型推测".to_string(),
            ..candidate
        };
        assert_eq!(
            candidate_to_memory(&source, &unsupported)
                .expect_err("candidate without source evidence must be rejected"),
            ("rejected_invalid", "candidate_not_explicit")
        );
    }

    #[test]
    fn response_parser_rejects_non_json_or_excess_candidates() {
        let response = br#"{"choices":[{"message":{"content":"{\"candidates\":[]}"}}]}"#;
        assert!(parse_extraction_response(response, StatusCode::OK).is_ok());

        let response = br#"{"choices":[{"message":{"content":"not json"}}]}"#;
        assert!(parse_extraction_response(response, StatusCode::OK).is_err());
    }

    #[test]
    fn missing_provider_configuration_is_recorded_without_memory_content() {
        run_async(async {
            let dir = temp_storage_dir("missing-config");
            let storage = Arc::new(Storage::open_in_dir(&dir).expect("open storage"));
            let source = stored_turn(&storage, "我喜欢黑色。");

            process_completed_turn(storage.clone(), None, source).await;

            let status = storage
                .latest_memory_candidate_audit()
                .expect("read audit status")
                .expect("configuration audit");
            assert_eq!(status.decision, "failed");
            assert_eq!(status.reason_code, "provider_configuration_failed");
            assert!(storage
                .list_active_memories(10)
                .expect("list memories")
                .is_empty());
            drop(storage);
            fs::remove_dir_all(dir).expect("remove test storage");
        });
    }

    #[test]
    fn explicit_preference_is_saved_with_openai_compatible_audit() {
        run_async(async {
            let payload = r#"{"candidates":[{"type":"semantic","subject":"颜色偏好","content":"用户喜欢黑色。","confidence":0.96,"importance":0.7,"evidence":"我喜欢黑色"}]}"#;
            let response_body = format!(
                r#"{{"choices":[{{"message":{{"content":{}}}}}],"usage":{{"prompt_tokens":21,"completion_tokens":12}}}}"#,
                serde_json::to_string(payload).expect("encode candidate payload")
            );
            let server = MockServer::start(response_body);
            let dir = temp_storage_dir("explicit-preference");
            let storage = Arc::new(Storage::open_in_dir(&dir).expect("open storage"));
            let source = stored_turn(&storage, "我喜欢黑色。");

            process_completed_turn(
                storage.clone(),
                Some(MemoryExtractionConfig {
                    base_url: server.base_url,
                    model: "memory-test".to_string(),
                    auth_mode: ProviderAuthMode::None,
                    api_key: None,
                }),
                source,
            )
            .await;

            let memories = storage
                .list_active_memories(10)
                .expect("list accepted memories");
            assert_eq!(memories.len(), 1);
            assert_eq!(memories[0].subject, "颜色偏好");
            let status = storage
                .latest_memory_candidate_audit()
                .expect("read audit status")
                .expect("accepted audit");
            assert_eq!(status.decision, "accepted");
            assert_eq!(status.extractor, "openai_compatible");
            drop(storage);
            fs::remove_dir_all(dir).expect("remove test storage");
        });
    }

    #[test]
    fn extractor_sends_only_the_user_source_to_local_mock_and_records_metrics() {
        run_async(async {
            let payload = r#"{"candidates":[{"type":"semantic","subject":"回复风格","content":"用户偏好简洁直接的中文回复。","confidence":0.9,"importance":0.6,"evidence":"长期偏好简洁直接的中文回复"}]}"#;
            let response_body = format!(
                r#"{{"choices":[{{"message":{{"content":{}}}}}],"usage":{{"prompt_tokens":17,"completion_tokens":9}}}}"#,
                serde_json::to_string(payload).expect("encode candidate payload")
            );
            let server = MockServer::start(response_body);
            let recorder = Arc::new(MemoryRecorder::default());
            let extractor = OpenAiMemoryExtractor::new(
                MemoryExtractionConfig {
                    base_url: server.base_url.clone(),
                    model: "mimo-test".to_string(),
                    auth_mode: ProviderAuthMode::ApiKey,
                    api_key: Some("test-key".to_string()),
                },
                recorder.clone(),
            )
            .expect("create extractor");

            let result = extractor
                .extract("我长期偏好简洁直接的中文回复。")
                .await
                .expect("extract candidate");

            assert_eq!(result.candidates.len(), 1);
            assert_eq!(result.prompt_tokens, Some(17));
            assert_eq!(result.completion_tokens, Some(9));
            let request = server.first_request();
            assert!(request.to_ascii_lowercase().contains("api-key: test-key"));
            let body = request.split("\r\n\r\n").nth(1).unwrap_or_default();
            assert!(body.contains("我长期偏好简洁直接的中文回复。"));
            assert!(!body.contains("assistant-only-content"));
            assert!(!body.contains("test-key"));
            assert!(body.contains(r#""stream":false"#));
            assert!(body.contains(r#""max_tokens":1024"#));
            assert_eq!(
                recorder.starts.lock().expect("starts")[0].capability,
                "memory.extract"
            );
            assert_eq!(
                recorder.finishes.lock().expect("finishes")[0].status,
                "completed"
            );
        });
    }

    fn run_async(future: impl Future<Output = ()>) {
        tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()
            .expect("build test runtime")
            .block_on(future);
    }

    fn stored_turn(storage: &Storage, user_content: &str) -> CompletedTurnMemorySource {
        let (conversation, user, assistant) = storage
            .append_completed_turn(crate::storage::CompletedTurn {
                conversation_id: None,
                new_conversation_title: "memory test",
                user_content,
                assistant_content: "知道了。",
                model: "chat-test",
                prompt_tokens: None,
                completion_tokens: None,
            })
            .expect("save source turn");
        CompletedTurnMemorySource {
            conversation_id: conversation.id,
            user_message_id: user.id,
            assistant_message_id: assistant.id,
            user_content: user_content.to_string(),
        }
    }

    fn temp_storage_dir(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "you-ai-memory-candidate-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system time")
                .as_nanos()
        ))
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
}
