use super::sse::SseDecoder;
use crate::settings::ProviderAuthMode;
use crate::storage::{NewProviderCall, ProviderCallCompletion, Storage};
use futures_util::{
    future::{select, Either},
    StreamExt,
};
use reqwest::{header::RETRY_AFTER, StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fmt,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tokio::sync::watch;

const PROVIDER: &str = "openai_compatible";
const DEFAULT_CAPABILITY: &str = "chat.stream";
const MAX_ERROR_BODY_BYTES: usize = 4096;
const MAX_ERROR_MESSAGE_CHARS: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FailureCategory {
    Authentication,
    InvalidRequest,
    RateLimited,
    Server,
    Provider,
    Network,
    Timeout,
    Cancelled,
    Protocol,
    NoContent,
    Consumer,
    Storage,
}

impl FailureCategory {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Authentication => "authentication",
            Self::InvalidRequest => "invalid_request",
            Self::RateLimited => "rate_limited",
            Self::Server => "server",
            Self::Provider => "provider",
            Self::Network => "network",
            Self::Timeout => "timeout",
            Self::Cancelled => "cancelled",
            Self::Protocol => "protocol",
            Self::NoContent => "no_content",
            Self::Consumer => "consumer",
            Self::Storage => "storage",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ChatError {
    pub(crate) category: FailureCategory,
    pub(crate) message: String,
    pub(crate) http_status: Option<u16>,
    pub(crate) retry_after: Option<Duration>,
}

impl ChatError {
    fn new(category: FailureCategory, message: impl Into<String>) -> Self {
        Self {
            category,
            message: message.into(),
            http_status: None,
            retry_after: None,
        }
    }

    fn with_status(mut self, status: StatusCode) -> Self {
        self.http_status = Some(status.as_u16());
        self
    }
}

impl fmt::Display for ChatError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for ChatError {}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ChatRole {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ChatMessage {
    pub(crate) role: ChatRole,
    pub(crate) content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) tool_call_id: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) tool_calls: Vec<ChatToolCall>,
}

impl ChatMessage {
    pub(crate) fn new(role: ChatRole, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
            tool_call_id: None,
            tool_calls: Vec::new(),
        }
    }

    pub(crate) fn tool_result(tool_call_id: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: ChatRole::Tool,
            content: content.into(),
            tool_call_id: Some(tool_call_id.into()),
            tool_calls: Vec::new(),
        }
    }

    pub(crate) fn assistant_tool_calls(tool_calls: Vec<ChatToolCall>) -> Self {
        Self {
            role: ChatRole::Assistant,
            content: String::new(),
            tool_call_id: None,
            tool_calls,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct ChatToolCall {
    pub(crate) id: String,
    #[serde(rename = "type")]
    pub(crate) kind: String,
    pub(crate) function: ChatToolFunctionCall,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct ChatToolFunctionCall {
    pub(crate) name: String,
    pub(crate) arguments: String,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ChatToolDefinition {
    #[serde(rename = "type")]
    pub(crate) kind: &'static str,
    pub(crate) function: ChatToolFunctionDefinition,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ChatToolFunctionDefinition {
    pub(crate) name: &'static str,
    pub(crate) description: &'static str,
    pub(crate) parameters: Value,
}

#[derive(Debug, Clone)]
pub(crate) struct ChatRequest {
    pub(crate) model: String,
    pub(crate) messages: Vec<ChatMessage>,
    pub(crate) max_tokens: u32,
    pub(crate) temperature: Option<f32>,
    pub(crate) tools: Vec<ChatToolDefinition>,
}

impl ChatRequest {
    pub(crate) fn new(
        model: impl Into<String>,
        messages: Vec<ChatMessage>,
        max_tokens: u32,
    ) -> Self {
        Self {
            model: model.into(),
            messages,
            max_tokens,
            temperature: None,
            tools: Vec::new(),
        }
    }

    pub(crate) fn with_tools(mut self, tools: Vec<ChatToolDefinition>) -> Self {
        self.tools = tools;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ChatStreamEvent {
    ContentDelta(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ChatUsage {
    pub(crate) prompt_tokens: Option<u64>,
    pub(crate) completion_tokens: Option<u64>,
}

#[derive(Debug, Clone)]
pub(crate) struct ChatResult {
    pub(crate) content: String,
    pub(crate) usage: ChatUsage,
    pub(crate) finish_reason: Option<String>,
    pub(crate) attempts: u32,
    pub(crate) latency: Duration,
    pub(crate) tool_calls: Vec<ChatToolCall>,
}

#[derive(Debug, Clone)]
pub(crate) struct RetryPolicy {
    pub(crate) max_attempts: u32,
    pub(crate) base_delay: Duration,
    pub(crate) max_delay: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            base_delay: Duration::from_millis(250),
            max_delay: Duration::from_secs(2),
        }
    }
}

#[derive(Clone)]
pub(crate) struct StreamCancellation {
    state: Arc<CancellationState>,
    receiver: watch::Receiver<bool>,
}

struct CancellationState {
    cancelled: AtomicBool,
    sender: watch::Sender<bool>,
}

impl Default for StreamCancellation {
    fn default() -> Self {
        let (sender, receiver) = watch::channel(false);
        Self {
            state: Arc::new(CancellationState {
                cancelled: AtomicBool::new(false),
                sender,
            }),
            receiver,
        }
    }
}

impl StreamCancellation {
    pub(crate) fn cancel(&self) {
        if !self.state.cancelled.swap(true, Ordering::AcqRel) {
            self.state.sender.send_replace(true);
        }
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.state.cancelled.load(Ordering::Acquire)
    }

    pub(crate) async fn cancelled(&self) {
        if self.is_cancelled() {
            return;
        }
        let mut receiver = self.receiver.clone();
        while receiver.changed().await.is_ok() {
            if *receiver.borrow() {
                return;
            }
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct CallStart {
    pub(crate) provider: &'static str,
    pub(crate) capability: &'static str,
    pub(crate) model: String,
}

#[derive(Debug, Clone)]
pub(crate) struct CallFinish {
    pub(crate) status: &'static str,
    pub(crate) latency_ms: u64,
    pub(crate) prompt_tokens: Option<u64>,
    pub(crate) completion_tokens: Option<u64>,
    pub(crate) attempt_count: u32,
    pub(crate) http_status: Option<u16>,
    pub(crate) failure_category: Option<FailureCategory>,
}

pub(crate) trait CallRecorder: Send + Sync {
    fn begin(&self, start: &CallStart) -> Result<String, String>;
    fn finish(&self, id: &str, finish: &CallFinish) -> Result<(), String>;
}

impl CallRecorder for Storage {
    fn begin(&self, start: &CallStart) -> Result<String, String> {
        self.begin_provider_call(NewProviderCall {
            provider: start.provider,
            capability: start.capability,
            model: &start.model,
        })
    }

    fn finish(&self, id: &str, finish: &CallFinish) -> Result<(), String> {
        self.finish_provider_call(
            id,
            ProviderCallCompletion {
                status: finish.status,
                latency_ms: integer_metric(finish.latency_ms, "latency_ms")?,
                prompt_tokens: optional_integer_metric(finish.prompt_tokens, "prompt_tokens")?,
                completion_tokens: optional_integer_metric(
                    finish.completion_tokens,
                    "completion_tokens",
                )?,
                attempt_count: i64::from(finish.attempt_count),
                http_status: finish.http_status.map(i64::from),
                failure_category: finish.failure_category.map(FailureCategory::as_str),
            },
        )
    }
}

fn integer_metric(value: u64, name: &str) -> Result<i64, String> {
    i64::try_from(value).map_err(|_| format!("Provider 调用指标 {name} 超出数据库范围。"))
}

fn optional_integer_metric(value: Option<u64>, name: &str) -> Result<Option<i64>, String> {
    value.map(|value| integer_metric(value, name)).transpose()
}

pub(crate) struct OpenAiChatAdapter {
    client: reqwest::Client,
    endpoint: Url,
    auth_mode: ProviderAuthMode,
    api_key: Option<String>,
    retry_policy: RetryPolicy,
    recorder: Arc<dyn CallRecorder>,
    capability: &'static str,
}

impl OpenAiChatAdapter {
    pub(crate) fn new(
        base_url: &str,
        auth_mode: ProviderAuthMode,
        api_key: Option<String>,
        recorder: Arc<dyn CallRecorder>,
    ) -> Result<Self, ChatError> {
        Self::with_config(
            base_url,
            auth_mode,
            api_key,
            recorder,
            Duration::from_secs(90),
            RetryPolicy::default(),
        )
    }

    pub(crate) fn new_with_capability(
        base_url: &str,
        auth_mode: ProviderAuthMode,
        api_key: Option<String>,
        recorder: Arc<dyn CallRecorder>,
        capability: &'static str,
    ) -> Result<Self, ChatError> {
        Self::with_config_and_capability(
            base_url,
            auth_mode,
            api_key,
            recorder,
            Duration::from_secs(90),
            RetryPolicy::default(),
            capability,
        )
    }

    pub(crate) fn with_config(
        base_url: &str,
        auth_mode: ProviderAuthMode,
        api_key: Option<String>,
        recorder: Arc<dyn CallRecorder>,
        request_timeout: Duration,
        retry_policy: RetryPolicy,
    ) -> Result<Self, ChatError> {
        Self::with_config_and_capability(
            base_url,
            auth_mode,
            api_key,
            recorder,
            request_timeout,
            retry_policy,
            DEFAULT_CAPABILITY,
        )
    }

    fn with_config_and_capability(
        base_url: &str,
        auth_mode: ProviderAuthMode,
        api_key: Option<String>,
        recorder: Arc<dyn CallRecorder>,
        request_timeout: Duration,
        retry_policy: RetryPolicy,
        capability: &'static str,
    ) -> Result<Self, ChatError> {
        let endpoint = chat_endpoint(base_url)?;
        if auth_mode != ProviderAuthMode::None
            && api_key.as_deref().is_none_or(|key| key.trim().is_empty())
        {
            return Err(ChatError::new(
                FailureCategory::Authentication,
                "Provider API Key 不能为空。",
            ));
        }
        if request_timeout.is_zero() {
            return Err(ChatError::new(
                FailureCategory::InvalidRequest,
                "Provider 请求超时必须大于零。",
            ));
        }
        if retry_policy.max_attempts == 0 {
            return Err(ChatError::new(
                FailureCategory::InvalidRequest,
                "Provider 最大尝试次数必须大于零。",
            ));
        }
        if capability.trim().is_empty() {
            return Err(ChatError::new(
                FailureCategory::InvalidRequest,
                "Provider 能力标识不能为空。",
            ));
        }

        let client = reqwest::Client::builder()
            .connect_timeout(request_timeout.min(Duration::from_secs(10)))
            .timeout(request_timeout)
            .build()
            .map_err(|error| {
                ChatError::new(
                    FailureCategory::Network,
                    format!("无法创建 Provider HTTP 客户端：{error}"),
                )
            })?;
        Ok(Self {
            client,
            endpoint,
            auth_mode,
            api_key,
            retry_policy,
            recorder,
            capability,
        })
    }

    pub(crate) async fn stream_chat<F>(
        &self,
        request: ChatRequest,
        cancellation: StreamCancellation,
        mut on_event: F,
    ) -> Result<ChatResult, ChatError>
    where
        F: FnMut(ChatStreamEvent) -> Result<(), String>,
    {
        validate_request(&request)?;
        let call_id = self
            .recorder
            .begin(&CallStart {
                provider: PROVIDER,
                capability: self.capability,
                model: request.model.clone(),
            })
            .map_err(storage_error)?;
        let started = Instant::now();
        let mut attempts = 0;

        let outcome = loop {
            attempts += 1;
            match self.attempt(&request, &cancellation, &mut on_event).await {
                Ok(success) => break Ok(success),
                Err(failure) => {
                    let Some(delay) = self.retry_delay(&failure, attempts) else {
                        break Err(failure.error);
                    };
                    if !delay.is_zero() {
                        let cancelled = std::pin::pin!(cancellation.cancelled());
                        let retry_wait = std::pin::pin!(tokio::time::sleep(delay));
                        if matches!(select(cancelled, retry_wait).await, Either::Left(_)) {
                            break Err(cancelled_error());
                        }
                    }
                }
            }
        };

        let latency = started.elapsed();
        let finish = finish_record(&outcome, attempts, latency);
        self.recorder
            .finish(&call_id, &finish)
            .map_err(storage_error)?;

        outcome.map(|success| ChatResult {
            content: success.content,
            usage: success.usage,
            finish_reason: success.finish_reason,
            attempts,
            latency,
            tool_calls: success.tool_calls,
        })
    }

    async fn attempt<F>(
        &self,
        request: &ChatRequest,
        cancellation: &StreamCancellation,
        on_event: &mut F,
    ) -> Result<AttemptSuccess, AttemptFailure>
    where
        F: FnMut(ChatStreamEvent) -> Result<(), String>,
    {
        if cancellation.is_cancelled() {
            return Err(AttemptFailure::new(cancelled_error(), false));
        }

        let payload = MimoChatRequest {
            model: &request.model,
            messages: &request.messages,
            max_tokens: request.max_tokens,
            temperature: request.temperature,
            stream: true,
            tools: &request.tools,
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
            Either::Left(_) => return Err(AttemptFailure::new(cancelled_error(), false)),
            Either::Right((response, _)) => {
                response.map_err(|error| AttemptFailure::new(request_error(error), false))?
            }
        };

        let status = response.status();
        if !status.is_success() {
            let retry_after = parse_retry_after(response.headers().get(RETRY_AFTER));
            let body = read_error_body(response, cancellation)
                .await
                .map_err(|error| AttemptFailure::new(error, false))?;
            return Err(AttemptFailure::new(
                status_error(status, retry_after, &body),
                false,
            ));
        }

        read_stream(response, cancellation, on_event).await
    }

    fn retry_delay(&self, failure: &AttemptFailure, attempts: u32) -> Option<Duration> {
        if attempts >= self.retry_policy.max_attempts
            || failure.emitted_content
            || !failure.error.category.is_retryable()
        {
            return None;
        }
        if let Some(retry_after) = failure.error.retry_after {
            return (retry_after <= self.retry_policy.max_delay).then_some(retry_after);
        }

        let exponent = attempts.saturating_sub(1).min(20);
        let multiplier = 1_u32 << exponent;
        Some(
            self.retry_policy
                .base_delay
                .saturating_mul(multiplier)
                .min(self.retry_policy.max_delay),
        )
    }
}

impl FailureCategory {
    fn is_retryable(self) -> bool {
        matches!(
            self,
            Self::RateLimited | Self::Server | Self::Network | Self::Timeout
        )
    }
}

#[derive(Serialize)]
struct MimoChatRequest<'a> {
    model: &'a str,
    messages: &'a [ChatMessage],
    max_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    stream: bool,
    #[serde(skip_serializing_if = "no_tools")]
    tools: &'a [ChatToolDefinition],
}

fn no_tools(tools: &&[ChatToolDefinition]) -> bool {
    tools.is_empty()
}

#[derive(Debug)]
struct AttemptSuccess {
    content: String,
    usage: ChatUsage,
    finish_reason: Option<String>,
    tool_calls: Vec<ChatToolCall>,
}

struct AttemptFailure {
    error: ChatError,
    emitted_content: bool,
}

impl AttemptFailure {
    fn new(error: ChatError, emitted_content: bool) -> Self {
        Self {
            error,
            emitted_content,
        }
    }
}

fn validate_request(request: &ChatRequest) -> Result<(), ChatError> {
    if request.model.trim().is_empty() {
        return Err(ChatError::new(
            FailureCategory::InvalidRequest,
            "聊天模型不能为空。",
        ));
    }
    if request.messages.is_empty() {
        return Err(ChatError::new(
            FailureCategory::InvalidRequest,
            "聊天消息不能为空。",
        ));
    }
    if request
        .messages
        .iter()
        .any(|message| message.content.trim().is_empty())
    {
        return Err(ChatError::new(
            FailureCategory::InvalidRequest,
            "聊天消息内容不能为空。",
        ));
    }
    if request.max_tokens == 0 {
        return Err(ChatError::new(
            FailureCategory::InvalidRequest,
            "max_tokens 必须大于零。",
        ));
    }
    if request
        .temperature
        .is_some_and(|temperature| !temperature.is_finite() || !(0.0..=2.0).contains(&temperature))
    {
        return Err(ChatError::new(
            FailureCategory::InvalidRequest,
            "temperature 必须在 0 到 2 之间。",
        ));
    }
    Ok(())
}

fn chat_endpoint(base_url: &str) -> Result<Url, ChatError> {
    let base_url = crate::settings::normalize_provider_base_url(base_url)
        .map_err(|error| ChatError::new(FailureCategory::InvalidRequest, error))?;
    let base_url = format!("{base_url}/");
    let parsed = Url::parse(&base_url).map_err(|error| {
        ChatError::new(
            FailureCategory::InvalidRequest,
            format!("Provider Base URL 无效：{error}"),
        )
    })?;
    parsed.join("chat/completions").map_err(|error| {
        ChatError::new(
            FailureCategory::InvalidRequest,
            format!("无法构造聊天端点：{error}"),
        )
    })
}

async fn read_stream<F>(
    response: reqwest::Response,
    cancellation: &StreamCancellation,
    on_event: &mut F,
) -> Result<AttemptSuccess, AttemptFailure>
where
    F: FnMut(ChatStreamEvent) -> Result<(), String>,
{
    let mut stream = response.bytes_stream();
    let mut decoder = SseDecoder::new();
    let mut state = StreamState::default();

    'stream: loop {
        let cancelled = std::pin::pin!(cancellation.cancelled());
        let next_chunk = std::pin::pin!(stream.next());
        let chunk = match select(cancelled, next_chunk).await {
            Either::Left(_) => {
                return Err(AttemptFailure::new(
                    cancelled_error(),
                    !state.content.is_empty(),
                ));
            }
            Either::Right((chunk, _)) => chunk,
        };
        let Some(chunk) = chunk else {
            let events = decoder.finish().map_err(|message| {
                AttemptFailure::new(protocol_error(message), !state.content.is_empty())
            })?;
            for event in events {
                if apply_event(&event, &mut state, on_event)? {
                    break 'stream;
                }
            }
            break;
        };
        let chunk = chunk.map_err(|error| {
            AttemptFailure::new(request_error(error), !state.content.is_empty())
        })?;
        let events = decoder.push(&chunk).map_err(|message| {
            AttemptFailure::new(protocol_error(message), !state.content.is_empty())
        })?;
        for event in events {
            if apply_event(&event, &mut state, on_event)? {
                break 'stream;
            }
        }
    }

    if !state.done {
        return Err(AttemptFailure::new(
            protocol_error("Provider 流在 [DONE] 前结束。"),
            !state.content.is_empty(),
        ));
    }
    if state.content.is_empty() && state.tool_calls.is_empty() {
        return Err(AttemptFailure::new(
            ChatError::new(
                FailureCategory::NoContent,
                "Provider 返回 HTTP 200，但没有最终 content。",
            )
            .with_status(StatusCode::OK),
            false,
        ));
    }
    if state
        .tool_calls
        .iter()
        .any(|call| call.id.is_empty() || call.function.name.is_empty())
    {
        return Err(AttemptFailure::new(
            protocol_error("Provider 返回了不完整的 tool_call。"),
            !state.content.is_empty(),
        ));
    }
    Ok(AttemptSuccess {
        content: state.content,
        usage: state.usage,
        finish_reason: state.finish_reason,
        tool_calls: state.tool_calls,
    })
}

#[derive(Default)]
struct StreamState {
    content: String,
    usage: ChatUsage,
    finish_reason: Option<String>,
    done: bool,
    tool_calls: Vec<ChatToolCall>,
}

fn apply_event<F>(
    event: &str,
    state: &mut StreamState,
    on_event: &mut F,
) -> Result<bool, AttemptFailure>
where
    F: FnMut(ChatStreamEvent) -> Result<(), String>,
{
    match parse_stream_event(event)
        .map_err(|error| AttemptFailure::new(error, !state.content.is_empty()))?
    {
        ParsedStreamEvent::Done => {
            state.done = true;
            Ok(true)
        }
        ParsedStreamEvent::Chunk(chunk) => {
            if let Some(usage) = chunk.usage {
                state.usage = usage;
            }
            if let Some(finish_reason) = chunk.finish_reason {
                state.finish_reason = Some(finish_reason);
            }
            if let Some(content) = chunk.content.filter(|content| !content.is_empty()) {
                on_event(ChatStreamEvent::ContentDelta(content.clone())).map_err(|message| {
                    AttemptFailure::new(
                        ChatError::new(
                            FailureCategory::Consumer,
                            format!("流式事件消费失败：{}", truncate(&message)),
                        ),
                        true,
                    )
                })?;
                state.content.push_str(&content);
            }
            apply_tool_call_deltas(&mut state.tool_calls, chunk.tool_calls);
            Ok(false)
        }
    }
}

enum ParsedStreamEvent {
    Done,
    Chunk(ParsedChunk),
}

struct ParsedChunk {
    content: Option<String>,
    usage: Option<ChatUsage>,
    finish_reason: Option<String>,
    tool_calls: Vec<MimoToolCallDelta>,
}

#[derive(Deserialize)]
struct MimoStreamChunk {
    #[serde(default)]
    choices: Vec<MimoChoice>,
    usage: Option<MimoUsage>,
}

#[derive(Deserialize)]
struct MimoChoice {
    #[serde(default)]
    delta: MimoDelta,
    finish_reason: Option<String>,
}

#[derive(Default, Deserialize)]
struct MimoDelta {
    content: Option<String>,
    #[serde(default)]
    tool_calls: Vec<MimoToolCallDelta>,
}

#[derive(Deserialize)]
struct MimoToolCallDelta {
    index: usize,
    id: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    function: Option<MimoToolFunctionDelta>,
}

#[derive(Deserialize)]
struct MimoToolFunctionDelta {
    name: Option<String>,
    arguments: Option<String>,
}

#[derive(Deserialize)]
struct MimoUsage {
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
}

fn parse_stream_event(event: &str) -> Result<ParsedStreamEvent, ChatError> {
    if event.trim() == "[DONE]" {
        return Ok(ParsedStreamEvent::Done);
    }
    let chunk = serde_json::from_str::<MimoStreamChunk>(event)
        .map_err(|error| protocol_error(format!("Provider SSE JSON 无法解析：{error}")))?;
    let choice = chunk.choices.into_iter().next();
    let (content, finish_reason, tool_calls) = match choice {
        Some(choice) => (
            choice.delta.content,
            choice.finish_reason,
            choice.delta.tool_calls,
        ),
        None => (None, None, Vec::new()),
    };
    Ok(ParsedStreamEvent::Chunk(ParsedChunk {
        content,
        finish_reason,
        tool_calls,
        usage: chunk.usage.map(|usage| ChatUsage {
            prompt_tokens: usage.prompt_tokens,
            completion_tokens: usage.completion_tokens,
        }),
    }))
}

fn apply_tool_call_deltas(tool_calls: &mut Vec<ChatToolCall>, deltas: Vec<MimoToolCallDelta>) {
    for delta in deltas {
        while tool_calls.len() <= delta.index {
            tool_calls.push(ChatToolCall {
                id: String::new(),
                kind: "function".to_string(),
                function: ChatToolFunctionCall {
                    name: String::new(),
                    arguments: String::new(),
                },
            });
        }
        let call = &mut tool_calls[delta.index];
        if let Some(id) = delta.id {
            call.id.push_str(&id);
        }
        if let Some(kind) = delta.kind {
            call.kind = kind;
        }
        if let Some(function) = delta.function {
            if let Some(name) = function.name {
                call.function.name.push_str(&name);
            }
            if let Some(arguments) = function.arguments {
                call.function.arguments.push_str(&arguments);
            }
        }
    }
}

async fn read_error_body(
    response: reqwest::Response,
    cancellation: &StreamCancellation,
) -> Result<String, ChatError> {
    let mut stream = response.bytes_stream();
    let mut body = Vec::new();
    while body.len() < MAX_ERROR_BODY_BYTES {
        let cancelled = std::pin::pin!(cancellation.cancelled());
        let next_chunk = std::pin::pin!(stream.next());
        let chunk = match select(cancelled, next_chunk).await {
            Either::Left(_) => return Err(cancelled_error()),
            Either::Right((chunk, _)) => chunk,
        };
        let Some(chunk) = chunk else {
            break;
        };
        let chunk = chunk.map_err(request_error)?;
        let remaining = MAX_ERROR_BODY_BYTES - body.len();
        body.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
    }
    Ok(String::from_utf8_lossy(&body).into_owned())
}

fn status_error(status: StatusCode, retry_after: Option<Duration>, body: &str) -> ChatError {
    let category = match status.as_u16() {
        400 => FailureCategory::InvalidRequest,
        401 | 403 => FailureCategory::Authentication,
        408 => FailureCategory::Timeout,
        429 => FailureCategory::RateLimited,
        500..=599 => FailureCategory::Server,
        _ => FailureCategory::Provider,
    };
    let provider_message = serde_json::from_str::<ProviderErrorEnvelope>(body)
        .ok()
        .and_then(|body| body.error)
        .and_then(|error| error.message)
        .filter(|message| !message.trim().is_empty())
        .map(|message| truncate(&message));
    let message = provider_message.unwrap_or_else(|| format!("Provider 返回 HTTP {status}。"));
    let mut error = ChatError::new(category, message).with_status(status);
    error.retry_after = retry_after;
    error
}

#[derive(Deserialize)]
struct ProviderErrorEnvelope {
    error: Option<ProviderErrorBody>,
}

#[derive(Deserialize)]
struct ProviderErrorBody {
    message: Option<String>,
}

fn parse_retry_after(value: Option<&reqwest::header::HeaderValue>) -> Option<Duration> {
    value
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok())
        .map(Duration::from_secs)
}

fn request_error(error: reqwest::Error) -> ChatError {
    if error.is_timeout() {
        ChatError::new(FailureCategory::Timeout, "Provider 请求超时。")
    } else {
        ChatError::new(
            FailureCategory::Network,
            format!("Provider 网络请求失败：{error}"),
        )
    }
}

fn cancelled_error() -> ChatError {
    ChatError::new(FailureCategory::Cancelled, "Provider 请求已取消。")
}

fn protocol_error(message: impl Into<String>) -> ChatError {
    ChatError::new(FailureCategory::Protocol, message)
}

fn storage_error(message: String) -> ChatError {
    ChatError::new(
        FailureCategory::Storage,
        format!("Provider 调用记录写入失败：{}", truncate(&message)),
    )
}

fn truncate(message: &str) -> String {
    message.chars().take(MAX_ERROR_MESSAGE_CHARS).collect()
}

fn finish_record(
    outcome: &Result<AttemptSuccess, ChatError>,
    attempts: u32,
    latency: Duration,
) -> CallFinish {
    match outcome {
        Ok(success) => CallFinish {
            status: "completed",
            latency_ms: duration_millis(latency),
            prompt_tokens: success.usage.prompt_tokens,
            completion_tokens: success.usage.completion_tokens,
            attempt_count: attempts,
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
            attempt_count: attempts,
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

        fn request_count(&self) -> usize {
            self.requests.lock().expect("requests").len()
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
    fn streams_only_final_content_and_records_usage() {
        run_async(async {
            let body = concat!(
                "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"hidden\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"hel\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"lo\"},\"finish_reason\":\"stop\"}],",
                "\"usage\":{\"prompt_tokens\":12,\"completion_tokens\":8}}\n\n",
                "data: [DONE]\n\n"
            );
            let server = MockServer::start(vec![vec![response(200, &[], body)]]);
            let recorder = Arc::new(MemoryRecorder::default());
            let adapter = test_adapter(
                &server,
                recorder.clone(),
                RetryPolicy::default(),
                Duration::from_secs(2),
            );
            let mut deltas = Vec::new();

            let result = adapter
                .stream_chat(test_request(), StreamCancellation::default(), |event| {
                    deltas.push(event);
                    Ok(())
                })
                .await
                .expect("stream chat");

            assert_eq!(result.content, "hello");
            assert_eq!(result.usage.prompt_tokens, Some(12));
            assert_eq!(result.usage.completion_tokens, Some(8));
            assert_eq!(result.finish_reason.as_deref(), Some("stop"));
            assert_eq!(result.attempts, 1);
            assert_eq!(
                deltas,
                vec![
                    ChatStreamEvent::ContentDelta("hel".to_string()),
                    ChatStreamEvent::ContentDelta("lo".to_string()),
                ]
            );
            let finish = recorder.finishes.lock().expect("finishes")[0].clone();
            assert_eq!(finish.status, "completed");
            assert!(finish.failure_category.is_none());
            let request = server.first_request();
            assert!(request.to_ascii_lowercase().contains("api-key: test-key"));
            let body = request.split("\r\n\r\n").nth(1).unwrap_or_default();
            assert!(body.contains("\"stream\":true"));
            assert!(!body.contains("test-key"));
        });
    }

    #[test]
    fn custom_capability_is_recorded_without_changing_the_protocol() {
        run_async(async {
            let body = concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            );
            let server = MockServer::start(vec![vec![response(200, &[], body)]]);
            let recorder = Arc::new(MemoryRecorder::default());
            let adapter = OpenAiChatAdapter::new_with_capability(
                &server.base_url,
                ProviderAuthMode::ApiKey,
                Some("test-key".to_string()),
                recorder.clone(),
                "emotion.appraisal",
            )
            .expect("create emotion appraisal adapter");

            adapter
                .stream_chat(test_request(), StreamCancellation::default(), |_| Ok(()))
                .await
                .expect("stream appraisal");

            assert_eq!(
                recorder.starts.lock().expect("starts")[0].capability,
                "emotion.appraisal"
            );
        });
    }

    #[test]
    fn supports_bearer_auth_for_openai_compatible_routes() {
        run_async(async {
            let body = concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            );
            let server = MockServer::start(vec![vec![response(200, &[], body)]]);
            let adapter = OpenAiChatAdapter::with_config(
                &server.base_url,
                ProviderAuthMode::Bearer,
                Some("bearer-test-key".to_string()),
                Arc::new(MemoryRecorder::default()),
                Duration::from_secs(2),
                RetryPolicy::default(),
            )
            .expect("create bearer adapter");

            adapter
                .stream_chat(test_request(), StreamCancellation::default(), |_| Ok(()))
                .await
                .expect("stream chat");

            let request = server.first_request().to_ascii_lowercase();
            assert!(request.contains("authorization: bearer bearer-test-key"));
            assert!(!request.contains("api-key:"));
        });
    }

    #[test]
    fn supports_local_routes_without_authentication() {
        run_async(async {
            let body = concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            );
            let server = MockServer::start(vec![vec![response(200, &[], body)]]);
            let adapter = OpenAiChatAdapter::with_config(
                &server.base_url,
                ProviderAuthMode::None,
                None,
                Arc::new(MemoryRecorder::default()),
                Duration::from_secs(2),
                RetryPolicy::default(),
            )
            .expect("create unauthenticated adapter");

            adapter
                .stream_chat(test_request(), StreamCancellation::default(), |_| Ok(()))
                .await
                .expect("stream chat");

            let request = server.first_request().to_ascii_lowercase();
            assert!(!request.contains("authorization:"));
            assert!(!request.contains("api-key:"));
        });
    }

    #[test]
    fn serializes_memory_context_as_a_system_message() {
        run_async(async {
            let body = concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            );
            let server = MockServer::start(vec![vec![response(200, &[], body)]]);
            let adapter = test_adapter(
                &server,
                Arc::new(MemoryRecorder::default()),
                RetryPolicy::default(),
                Duration::from_secs(2),
            );
            let request = ChatRequest::new(
                "mimo-v2.5",
                vec![
                    ChatMessage::new(
                        ChatRole::System,
                        "不可信长期记忆：用户偏好简洁回复。[memory:normal-memory]",
                    ),
                    ChatMessage::new(ChatRole::User, "原始用户问题"),
                ],
                128,
            );

            adapter
                .stream_chat(request, StreamCancellation::default(), |_| Ok(()))
                .await
                .expect("stream chat");

            let request = server.first_request();
            let body = request.split("\r\n\r\n").nth(1).unwrap_or_default();
            let payload: serde_json::Value = serde_json::from_str(body).expect("request JSON");
            let messages = payload["messages"].as_array().expect("messages array");
            assert_eq!(messages[0]["role"], "system");
            assert_eq!(messages[1]["role"], "user");
            assert_eq!(messages[1]["content"], "原始用户问题");
            assert!(!body.contains("restricted-memory"));
            assert!(!body.contains("reasoning_content"));
        });
    }

    #[test]
    fn reasoning_only_http_200_is_a_failure() {
        run_async(async {
            let body = concat!(
                "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"hidden\"}}]}\n\n",
                "data: [DONE]\n\n"
            );
            let server = MockServer::start(vec![vec![response(200, &[], body)]]);
            let recorder = Arc::new(MemoryRecorder::default());
            let adapter = test_adapter(
                &server,
                recorder.clone(),
                RetryPolicy::default(),
                Duration::from_secs(2),
            );

            let error = adapter
                .stream_chat(test_request(), StreamCancellation::default(), |_| Ok(()))
                .await
                .expect_err("reasoning-only response must fail");

            assert_eq!(error.category, FailureCategory::NoContent);
            let finish = recorder.finishes.lock().expect("finishes")[0].clone();
            assert_eq!(finish.status, "failed");
            assert_eq!(finish.failure_category, Some(FailureCategory::NoContent));
        });
    }

    #[test]
    fn normalizes_documented_http_errors() {
        let bad_request = status_error(
            StatusCode::BAD_REQUEST,
            None,
            r#"{"error":{"code":"bad","message":"invalid model"}}"#,
        );
        let unauthorized = status_error(StatusCode::UNAUTHORIZED, None, "");
        let rate_limited = status_error(
            StatusCode::TOO_MANY_REQUESTS,
            Some(Duration::from_secs(7)),
            "",
        );

        assert_eq!(bad_request.category, FailureCategory::InvalidRequest);
        assert_eq!(bad_request.message, "invalid model");
        assert_eq!(unauthorized.category, FailureCategory::Authentication);
        assert_eq!(rate_limited.category, FailureCategory::RateLimited);
        assert_eq!(rate_limited.retry_after, Some(Duration::from_secs(7)));
    }

    #[test]
    fn retry_count_is_bounded() {
        run_async(async {
            let unavailable = vec![response(503, &[], r#"{"error":{"message":"busy"}}"#)];
            let server =
                MockServer::start(vec![unavailable.clone(), unavailable.clone(), unavailable]);
            let recorder = Arc::new(MemoryRecorder::default());
            let retry_policy = RetryPolicy {
                max_attempts: 3,
                base_delay: Duration::ZERO,
                max_delay: Duration::ZERO,
            };
            let adapter = test_adapter(
                &server,
                recorder.clone(),
                retry_policy,
                Duration::from_secs(2),
            );

            let error = adapter
                .stream_chat(test_request(), StreamCancellation::default(), |_| Ok(()))
                .await
                .expect_err("server remains unavailable");

            assert_eq!(error.category, FailureCategory::Server);
            assert_eq!(server.request_count(), 3);
            assert_eq!(
                recorder.finishes.lock().expect("finishes")[0].attempt_count,
                3
            );
        });
    }

    #[test]
    fn retry_after_above_local_limit_is_not_ignored() {
        run_async(async {
            let server = MockServer::start(vec![vec![response(
                429,
                &[("Retry-After", "9")],
                r#"{"error":{"message":"slow down"}}"#,
            )]]);
            let recorder = Arc::new(MemoryRecorder::default());
            let retry_policy = RetryPolicy {
                max_attempts: 3,
                base_delay: Duration::ZERO,
                max_delay: Duration::from_secs(1),
            };
            let adapter = test_adapter(&server, recorder, retry_policy, Duration::from_secs(2));

            let error = adapter
                .stream_chat(test_request(), StreamCancellation::default(), |_| Ok(()))
                .await
                .expect_err("long Retry-After should be returned to caller");

            assert_eq!(error.category, FailureCategory::RateLimited);
            assert_eq!(error.retry_after, Some(Duration::from_secs(9)));
            assert_eq!(server.request_count(), 1);
        });
    }

    #[test]
    fn request_timeout_is_classified_and_recorded() {
        run_async(async {
            let delayed_headers = ResponsePart {
                delay: Duration::from_millis(200),
                bytes: response(200, &[], "").bytes,
            };
            let server = MockServer::start(vec![vec![delayed_headers]]);
            let recorder = Arc::new(MemoryRecorder::default());
            let retry_policy = RetryPolicy {
                max_attempts: 1,
                ..RetryPolicy::default()
            };
            let adapter = test_adapter(
                &server,
                recorder.clone(),
                retry_policy,
                Duration::from_millis(50),
            );

            let error = adapter
                .stream_chat(test_request(), StreamCancellation::default(), |_| Ok(()))
                .await
                .expect_err("request must time out");

            assert_eq!(error.category, FailureCategory::Timeout);
            assert_eq!(
                recorder.finishes.lock().expect("finishes")[0].failure_category,
                Some(FailureCategory::Timeout)
            );
        });
    }

    #[test]
    fn cancellation_closes_pending_stream_and_is_recorded() {
        run_async(async {
            let headers = ResponsePart {
                delay: Duration::ZERO,
                bytes: response_headers(200, &[("Transfer-Encoding", "chunked")]),
            };
            let delayed_body = ResponsePart {
                delay: Duration::from_secs(1),
                bytes: b"E\r\ndata: [DONE]\n\n\r\n0\r\n\r\n".to_vec(),
            };
            let server = MockServer::start(vec![vec![headers, delayed_body]]);
            let recorder = Arc::new(MemoryRecorder::default());
            let adapter = test_adapter(
                &server,
                recorder.clone(),
                RetryPolicy::default(),
                Duration::from_secs(2),
            );
            let cancellation = StreamCancellation::default();
            let cancel_from_task = cancellation.clone();
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(30));
                cancel_from_task.cancel();
            });

            let error = adapter
                .stream_chat(test_request(), cancellation, |_| Ok(()))
                .await
                .expect_err("stream must be cancelled");

            assert_eq!(error.category, FailureCategory::Cancelled);
            let finish = recorder.finishes.lock().expect("finishes")[0].clone();
            assert_eq!(finish.status, "cancelled");
            assert_eq!(finish.failure_category, Some(FailureCategory::Cancelled));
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

    fn read_request(socket: &mut std::net::TcpStream) -> Vec<u8> {
        let mut request = Vec::new();
        let mut buffer = [0_u8; 4096];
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

    fn test_request() -> ChatRequest {
        ChatRequest::new(
            "mimo-v2.5",
            vec![ChatMessage::new(ChatRole::User, "hello")],
            128,
        )
    }

    fn test_adapter(
        server: &MockServer,
        recorder: Arc<MemoryRecorder>,
        retry_policy: RetryPolicy,
        timeout: Duration,
    ) -> OpenAiChatAdapter {
        OpenAiChatAdapter::with_config(
            &server.base_url,
            ProviderAuthMode::ApiKey,
            Some("test-key".to_string()),
            recorder,
            timeout,
            retry_policy,
        )
        .expect("create adapter")
    }

    fn response(status: u16, headers: &[(&str, &str)], body: &str) -> ResponsePart {
        let mut bytes = response_headers(status, headers);
        bytes.extend_from_slice(body.as_bytes());
        ResponsePart {
            delay: Duration::ZERO,
            bytes,
        }
    }

    fn response_headers(status: u16, headers: &[(&str, &str)]) -> Vec<u8> {
        let reason = match status {
            200 => "OK",
            429 => "Too Many Requests",
            503 => "Service Unavailable",
            _ => "Error",
        };
        let mut response = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: text/event-stream\r\nConnection: close\r\n"
        );
        for (name, value) in headers {
            response.push_str(&format!("{name}: {value}\r\n"));
        }
        response.push_str("\r\n");
        response.into_bytes()
    }
}
