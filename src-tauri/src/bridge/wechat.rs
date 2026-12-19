//! 微信 iLink Bot 通道（https://ilinkai.weixin.qq.com，腾讯官方 Bot API）。
//!
//! 协议要点（参考 HiyoriAI electron/bridges/adapters/wechat.ts 实现重写为 Rust）：
//! - 全部走 HTTP 长轮询（无 WebSocket）：getupdates 35s 长轮询（客户端超时 40s）。
//! - 扫码登录：get_bot_qrcode → 轮询 get_qrcode_status（wait/scaned/confirmed/expired），
//!   confirmed 拿 bot_token；token 存 Windows 凭据管理器，账号元数据落 JSON 文件。
//! - get_updates_buf 游标每次响应后立即持久化（防重启重放）。
//! - context_token 按用户缓存，发消息必带（回复路由关键）。
//! - 白名单：首个发消息的用户自动配对为 owner，此后只响应 owner。

use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};

const ILINK_APP_ID: &str = "bot";
const ILINK_CLIENT_VERSION: &str = "131584"; // (2<<16)|(2<<8)
const CHANNEL_VERSION: &str = "2.2.0";
const DEFAULT_BASE_URL: &str = "https://ilinkai.weixin.qq.com";
const LONG_POLL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(40);
const API_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);
const QR_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(35);
const QR_LOGIN_DEADLINE: std::time::Duration = std::time::Duration::from_secs(480);
const MAX_MESSAGE_CHARS: usize = 1600;
const MAX_CONSECUTIVE_FAILURES: u32 = 3;
const MAX_QR_REFRESH: u32 = 3;
/// 桥接会话等待 Agent 回复的上限。
const REPLY_WAIT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);
const WECHAT_KEYRING_TARGET: &str = "you_ai_wechat_token";

fn diag(message: &str) {
    crate::memory_bridge::diag_log(&format!("[wechat] {message}"));
}

// ---------- 凭据与状态持久化 ----------

#[derive(Debug, Clone, serde::Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WeChatAccount {
    pub(crate) account_id: String,
    pub(crate) base_url: String,
    pub(crate) user_id: Option<String>,
    pub(crate) saved_at: String,
}

#[derive(Debug, Clone, Default, serde::Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct WeChatState {
    sync_buf: String,
    context_tokens: HashMap<String, String>,
    /// 已发过「仅限所有者」提示的用户，避免骚扰。
    rejected_notified: Vec<String>,
}

fn account_file(data_dir: &std::path::Path) -> PathBuf {
    data_dir.join("wechat-account.json")
}

fn state_file(data_dir: &std::path::Path) -> PathBuf {
    data_dir.join("wechat-state.json")
}

fn load_state(data_dir: &std::path::Path) -> WeChatState {
    std::fs::read_to_string(state_file(data_dir))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_state(data_dir: &std::path::Path, state: &WeChatState) {
    if let Ok(text) = serde_json::to_string(state) {
        let _ = std::fs::write(state_file(data_dir), text);
    }
}

pub(crate) fn load_account(data_dir: &std::path::Path) -> Option<WeChatAccount> {
    std::fs::read_to_string(account_file(data_dir))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
}

fn save_account(data_dir: &std::path::Path, account: &WeChatAccount) -> Result<(), String> {
    let text = serde_json::to_string_pretty(account).map_err(|error| error.to_string())?;
    std::fs::write(account_file(data_dir), text).map_err(|error| format!("无法保存微信账号：{error}"))
}

pub(crate) fn clear_account(data_dir: &std::path::Path) {
    if let Some(account) = load_account(data_dir) {
        delete_token(&account.account_id);
    }
    let _ = std::fs::remove_file(account_file(data_dir));
    let _ = std::fs::remove_file(state_file(data_dir));
}

fn save_token(account_id: &str, token: &str) -> Result<(), String> {
    keyring::Entry::new_with_target(WECHAT_KEYRING_TARGET, "you_ai", account_id)
        .and_then(|entry| entry.set_password(token))
        .map_err(|error| format!("无法保存微信令牌到凭据管理器：{error}"))
}

pub(crate) fn load_token(account_id: &str) -> Option<String> {
    keyring::Entry::new_with_target(WECHAT_KEYRING_TARGET, "you_ai", account_id)
        .ok()
        .and_then(|entry| entry.get_password().ok())
}

fn delete_token(account_id: &str) {
    if let Ok(entry) = keyring::Entry::new_with_target(WECHAT_KEYRING_TARGET, "you_ai", account_id) {
        let _ = entry.delete_credential();
    }
}

// ---------- HTTP 协议层 ----------

fn random_wechat_uin() -> String {
    use base64::Engine;
    let mut bytes = [0u8; 4];
    getrandom::fill(&mut bytes).unwrap_or_else(|_| {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.subsec_nanos())
            .unwrap_or(0);
        bytes.copy_from_slice(&now.to_le_bytes());
    });
    base64::engine::general_purpose::STANDARD.encode(u32::from_le_bytes(bytes).to_string())
}

fn base_info() -> Value {
    json!({ "channel_version": CHANNEL_VERSION })
}

/// iLink 请求错误分类：超时是长轮询常态，必须与其它失败区分处理
///（reqwest 的 Display 不含 timeout 字样，靠字符串匹配会全部误判）。
#[derive(Debug)]
enum ILinkError {
    Timeout(String),
    Network(String),
    Http(u16, String),
    Parse(String),
}

impl std::fmt::Display for ILinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Timeout(message) => write!(f, "{message}"),
            Self::Network(message) => write!(f, "{message}"),
            Self::Http(status, message) => write!(f, "iLink HTTP {status}（{message}）"),
            Self::Parse(message) => write!(f, "{message}"),
        }
    }
}

impl From<ILinkError> for String {
    fn from(error: ILinkError) -> Self {
        error.to_string()
    }
}

async fn ilink_post(
    client: &reqwest::Client,
    base_url: &str,
    endpoint: &str,
    payload: Value,
    token: Option<&str>,
    timeout: std::time::Duration,
) -> Result<Value, ILinkError> {
    let url = format!(
        "{}/{}",
        base_url.trim_end_matches('/'),
        endpoint.trim_start_matches('/')
    );
    let mut request = client
        .post(url)
        .timeout(timeout)
        .header("Content-Type", "application/json")
        .header("AuthorizationType", "ilink_bot_token")
        .header("X-WECHAT-UIN", random_wechat_uin())
        .header("iLink-App-Id", ILINK_APP_ID)
        .header("iLink-App-ClientVersion", ILINK_CLIENT_VERSION)
        .json(&payload);
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    let response = request.send().await.map_err(|error| {
        if error.is_timeout() {
            ILinkError::Timeout(format!("iLink 超时（{endpoint}）"))
        } else {
            ILinkError::Network(format!("iLink 请求失败（{endpoint}）：{error}"))
        }
    })?;
    let status = response.status();
    if !status.is_success() {
        // 保留响应体片段辅助排障（鉴权类错误信息在 body 里）。
        let body = response.text().await.unwrap_or_default();
        return Err(ILinkError::Http(
            status.as_u16(),
            format!("{endpoint}: {}", body.chars().take(300).collect::<String>()),
        ));
    }
    response
        .json::<Value>()
        .await
        .map_err(|error| ILinkError::Parse(format!("iLink 响应解析失败（{endpoint}）：{error}")))
}

/// 文本分片（4000 字符上限，优先在换行处切）。
fn split_message(text: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut remaining = text;
    while !remaining.is_empty() {
        if remaining.chars().count() <= MAX_MESSAGE_CHARS {
            chunks.push(remaining.to_string());
            break;
        }
        let window: String = remaining.chars().take(MAX_MESSAGE_CHARS).collect();
        let cut = window.rfind('\n').filter(|index| *index > MAX_MESSAGE_CHARS / 2);
        let cut_bytes = cut.unwrap_or(window.len());
        let (head, tail) = remaining.split_at(cut_bytes);
        chunks.push(head.to_string());
        remaining = tail.trim_start();
    }
    chunks
}

// ---------- 扫码登录 ----------

#[derive(Debug, Deserialize)]
struct QrResponse {
    ret: Option<i64>,
    qrcode: Option<String>,
    qrcode_img_content: Option<String>,
    errmsg: Option<String>,
}

#[derive(Debug, Deserialize)]
struct QrStatusResponse {
    status: Option<String>,
    ilink_bot_id: Option<String>,
    bot_token: Option<String>,
    baseurl: Option<String>,
    ilink_user_id: Option<String>,
    redirect_host: Option<String>,
}

fn qr_data_url(content: &str) -> Result<String, String> {
    use base64::Engine;
    let code = qrcode::QrCode::new(content.as_bytes())
        .map_err(|error| format!("二维码生成失败：{error}"))?;
    let svg = code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(256, 256)
        .build();
    Ok(format!(
        "data:image/svg+xml;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(svg)
    ))
}

fn emit_login_state(app: &AppHandle, status: &str, qr: Option<String>, error: Option<String>) {
    let _ = app.emit(
        "wechat-login-state",
        json!({ "status": status, "qrDataUrl": qr, "error": error }),
    );
}

async fn fetch_qr(client: &reqwest::Client, base_url: &str) -> Result<(String, String), String> {
    let value = ilink_post(
        client,
        base_url,
        "ilink/bot/get_bot_qrcode?bot_type=3",
        json!({}),
        None,
        QR_TIMEOUT,
    )
    .await?;
    let parsed: QrResponse =
        serde_json::from_value(value).map_err(|error| format!("二维码响应解析失败：{error}"))?;
    if parsed.ret.unwrap_or(0) != 0 {
        return Err(parsed.errmsg.unwrap_or_else(|| "获取二维码失败。".to_string()));
    }
    let qrcode = parsed.qrcode.ok_or_else(|| "二维码响应缺少内容。".to_string())?;
    let raw_url = parsed.qrcode_img_content.unwrap_or_else(|| qrcode.clone());
    let data_url = qr_data_url(&raw_url)?;
    Ok((qrcode, data_url))
}

/// 扫码登录流程：异步任务驱动，进度经 wechat-login-state 事件推给设置页。
/// 成功后保存凭据并调用 on_confirmed（由调用方决定是否立即上线）。
pub(crate) async fn qr_login(app: AppHandle, data_dir: PathBuf) {
    let client = reqwest::Client::new();
    let mut base_url = DEFAULT_BASE_URL.to_string();
    let mut refresh_count = 0u32;

    let (mut qrcode, mut data_url) = match fetch_qr(&client, &base_url).await {
        Ok(pair) => pair,
        Err(error) => {
            emit_login_state(&app, "error", None, Some(error));
            return;
        }
    };
    emit_login_state(&app, "pending", Some(data_url.clone()), None);

    let deadline = std::time::Instant::now() + QR_LOGIN_DEADLINE;
    while std::time::Instant::now() < deadline {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        let status_result = ilink_post(
            &client,
            &base_url,
            &format!("ilink/bot/get_qrcode_status?qrcode={qrcode}"),
            json!({}),
            None,
            QR_TIMEOUT,
        )
        .await;
        let status: QrStatusResponse = match status_result
            .and_then(|value| {
                serde_json::from_value(value).map_err(|error| ILinkError::Parse(error.to_string()))
            })
        {
            Ok(status) => status,
            Err(error) => {
                diag(&format!("qr status poll error: {error}"));
                continue;
            }
        };
        match status.status.as_deref().unwrap_or("wait") {
            "scaned" => emit_login_state(&app, "scanned", Some(data_url.clone()), None),
            "scaned_but_redirect" => {
                if let Some(host) = status.redirect_host {
                    base_url = format!("https://{host}");
                }
            }
            "expired" => {
                refresh_count += 1;
                if refresh_count > MAX_QR_REFRESH {
                    emit_login_state(&app, "expired", None, Some("二维码多次过期。".to_string()));
                    return;
                }
                match fetch_qr(&client, DEFAULT_BASE_URL).await {
                    Ok((new_qr, new_url)) => {
                        qrcode = new_qr;
                        data_url = new_url;
                        emit_login_state(&app, "pending", Some(data_url.clone()), None);
                    }
                    Err(error) => {
                        emit_login_state(&app, "error", None, Some(error));
                        return;
                    }
                }
            }
            "confirmed" => {
                let (Some(account_id), Some(token)) = (status.ilink_bot_id, status.bot_token) else {
                    emit_login_state(&app, "error", None, Some("登录凭证不完整。".to_string()));
                    return;
                };
                let account = WeChatAccount {
                    account_id: account_id.clone(),
                    base_url: status
                        .baseurl
                        .filter(|url| !url.trim().is_empty())
                        .unwrap_or_else(|| base_url.clone()),
                    user_id: status.ilink_user_id,
                    saved_at: time::OffsetDateTime::now_utc()
                        .format(&time::format_description::well_known::Rfc3339)
                        .unwrap_or_default(),
                };
                if let Err(error) = save_token(&account_id, &token) {
                    emit_login_state(&app, "error", None, Some(error));
                    return;
                }
                if let Err(error) = save_account(&data_dir, &account) {
                    emit_login_state(&app, "error", None, Some(error));
                    return;
                }
                diag(&format!("login confirmed account={}", masked_id(&account_id)));
                emit_login_state(&app, "confirmed", None, None);
                return;
            }
            _ => {}
        }
    }
    emit_login_state(&app, "expired", None, Some("登录超时。".to_string()));
}

// ---------- Bot 长轮询 ----------

pub(crate) struct WeChatBotContext {
    pub(crate) app: AppHandle,
    pub(crate) data_dir: PathBuf,
    pub(crate) provider: Arc<crate::ProviderState>,
    pub(crate) agent_state: Arc<crate::agent::AgentState>,
    pub(crate) mcp: Arc<crate::mcp::McpRuntime>,
}

#[derive(Debug, Deserialize)]
struct GetUpdatesResponse {
    ret: Option<i64>,
    msgs: Option<Vec<ILinkMessage>>,
    get_updates_buf: Option<String>,
    errmsg: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ILinkMessage {
    from_user_id: Option<String>,
    context_token: Option<String>,
    message_type: Option<i64>,
    message_state: Option<i64>,
    item_list: Option<Vec<ILinkItem>>,
}

#[derive(Debug, Deserialize)]
struct ILinkItem {
    #[serde(rename = "type")]
    item_type: Option<i64>,
    text_item: Option<ILinkText>,
    voice_item: Option<ILinkText>,
}

#[derive(Debug, Deserialize)]
struct ILinkText {
    text: Option<String>,
}

fn extract_text(message: &ILinkMessage) -> String {
    let mut parts = Vec::new();
    for item in message.item_list.as_deref().unwrap_or(&[]) {
        match item.item_type {
            Some(1) => {
                if let Some(text) = item.text_item.as_ref().and_then(|item| item.text.as_deref()) {
                    parts.push(text.to_string());
                }
            }
            Some(3) => {
                if let Some(text) = item.voice_item.as_ref().and_then(|item| item.text.as_deref()) {
                    parts.push(format!("[用户发送了语音消息：「{text}」]"));
                }
            }
            _ => {}
        }
    }
    parts.join("\n").trim().to_string()
}

/// 启动微信 Bot（长轮询）。返回（stop 句柄, 状态槽）。
/// 前置：已存在有效凭据（load_account + load_token）。
pub(crate) fn start_bot(context: WeChatBotContext) -> Result<(tokio::sync::watch::Sender<bool>, Arc<Mutex<String>>), String> {
    let account = load_account(&context.data_dir)
        .ok_or_else(|| "微信未登录：请先在设置中扫码登录。".to_string())?;
    let token = load_token(&account.account_id)
        .ok_or_else(|| "微信令牌缺失：请重新扫码登录。".to_string())?;
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let status: Arc<Mutex<String>> = Arc::new(Mutex::new("connecting".to_string()));
    let status_for_task = status.clone();
    tauri::async_runtime::spawn(async move {
        poll_loop(context, account, token, stop_rx, status_for_task).await;
    });
    Ok((stop_tx, status))
}

fn set_status(status: &Arc<Mutex<String>>, value: &str, app: &AppHandle) {
    *status.lock().expect("wechat status lock") = value.to_string();
    let _ = app.emit("wechat-status", json!({ "status": value }));
}

async fn poll_loop(
    context: WeChatBotContext,
    account: WeChatAccount,
    token: String,
    mut stop: tokio::sync::watch::Receiver<bool>,
    status: Arc<Mutex<String>>,
) {
    let client = reqwest::Client::new();
    let mut state = load_state(&context.data_dir);
    let mut consecutive_failures = 0u32;
    set_status(&status, "online", &context.app);
    diag(&format!("bot online account={}", masked_id(&account.account_id)));

    loop {
        if *stop.borrow() {
            break;
        }
        let poll = ilink_post(
            &client,
            &account.base_url,
            "ilink/bot/getupdates",
            json!({ "get_updates_buf": state.sync_buf, "base_info": base_info() }),
            Some(&token),
            LONG_POLL_TIMEOUT,
        );
        let result = tokio::select! {
            _ = stop.changed() => break,
            result = poll => result,
        };
        match result {
            Ok(value) => {
                let parsed: GetUpdatesResponse = match serde_json::from_value(value) {
                    Ok(parsed) => parsed,
                    Err(error) => {
                        diag(&format!("getupdates parse error: {error}"));
                        consecutive_failures += 1;
                        backoff(consecutive_failures).await;
                        continue;
                    }
                };
                if parsed.ret.unwrap_or(0) == 0 {
                    consecutive_failures = 0;
                    if let Some(buf) = parsed.get_updates_buf {
                        if buf != state.sync_buf {
                            state.sync_buf = buf;
                            // 游标立即持久化：防重启重放。
                            save_state(&context.data_dir, &state);
                        }
                    }
                    if let Some(messages) = parsed.msgs {
                        for message in messages {
                            handle_message(
                                &context, &client, &account, &token, &mut state, message, &stop,
                            )
                            .await;
                        }
                    }
                } else {
                    diag(&format!(
                        "getupdates ret={:?} errmsg={:?}",
                        parsed.ret, parsed.errmsg
                    ));
                    consecutive_failures += 1;
                    if consecutive_failures >= MAX_CONSECUTIVE_FAILURES {
                        // 连续业务非零才判凭证失效；网络抖动走 Network 分支不计入。
                        set_status(&status, "auth_invalid", &context.app);
                        diag("credentials invalid after consecutive failures, bot stopped");
                        break;
                    }
                }
            }
            Err(error) => match &error {
                // 长轮询超时是常态（服务端 35s 无消息会断开）：直接重试，不计失败。
                ILinkError::Timeout(_) => continue,
                // 网络错误只退避重试，不推进凭证失效判定（HiyoriAI 参考实现同策略）。
                ILinkError::Network(message) => {
                    diag(&format!("poll network error: {message}"));
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                }
                other => {
                    diag(&format!("poll error: {other}"));
                    consecutive_failures += 1;
                    backoff(consecutive_failures).await;
                }
            },
        }
    }
    // 退出落盘前校验账号未被解绑删除：unpair 会清状态文件，
    // 这里无条件写回会让已删的旧游标/context_token「复活」污染下一个账号。
    let account_still_current = load_account(&context.data_dir)
        .map(|current| current.account_id == account.account_id)
        .unwrap_or(false);
    if account_still_current {
        save_state(&context.data_dir, &state);
    }
    set_status(&status, "offline", &context.app);
    diag("bot offline");
}

async fn backoff(consecutive_failures: u32) {
    let seconds = if consecutive_failures >= MAX_CONSECUTIVE_FAILURES {
        30
    } else {
        2
    };
    tokio::time::sleep(std::time::Duration::from_secs(seconds)).await;
}

async fn send_text(
    client: &reqwest::Client,
    account: &WeChatAccount,
    token: &str,
    context_token: Option<&str>,
    user_id: &str,
    text: &str,
) -> Result<(), String> {
    let client_id = format!(
        "lp-{}-{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or(0),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.subsec_nanos())
            .unwrap_or(0)
    );
    // 参考实现省略缺失字段而非发 null（服务端可能严格校验）。
    let mut msg = json!({
        "from_user_id": "",
        "to_user_id": user_id,
        "client_id": client_id,
        "message_type": 2,
        "message_state": 2,
        "item_list": [{ "type": 1, "text_item": { "text": text } }],
    });
    if let Some(token) = context_token {
        msg["context_token"] = json!(token);
    }
    ilink_post(
        client,
        &account.base_url,
        "ilink/bot/sendmessage",
        json!({ "msg": msg, "base_info": base_info() }),
        Some(token),
        API_TIMEOUT,
    )
    .await?;
    Ok(())
}

async fn send_chunks(
    client: &reqwest::Client,
    account: &WeChatAccount,
    token: &str,
    context_token: Option<&str>,
    user_id: &str,
    text: &str,
) {
    let chunks = split_message(text);
    let multi = chunks.len() > 1;
    for chunk in chunks {
        if let Err(error) = send_text(client, account, token, context_token, user_id, &chunk).await {
            diag(&format!("send failed: {error}"));
            return;
        }
        if multi {
            // 片间 350ms 防限流。
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        }
    }
}

async fn send_typing(
    client: &reqwest::Client,
    account: &WeChatAccount,
    token: &str,
    user_id: &str,
    typing: bool,
) {
    let _ = ilink_post(
        client,
        &account.base_url,
        "ilink/bot/sendtyping",
        json!({
            "to_user_id": user_id,
            "typing": if typing { 1 } else { 2 },
            "base_info": base_info(),
        }),
        Some(token),
        std::time::Duration::from_secs(5),
    )
    .await;
}

async fn handle_message(
    context: &WeChatBotContext,
    client: &reqwest::Client,
    account: &WeChatAccount,
    token: &str,
    state: &mut WeChatState,
    message: ILinkMessage,
    stop: &tokio::sync::watch::Receiver<bool>,
) {
    // 仅处理用户发来的完成态消息。
    if message.message_type != Some(1) || message.message_state != Some(2) {
        return;
    }
    let text = extract_text(&message);
    if text.is_empty() {
        // 非文本消息（图片/文件/视频）：owner 发来时给一句能力说明，避免石沉大海；
        // 非配对用户不回（防骚扰）。
        if has_media(&message) {
            if let Some(from_user) = message.from_user_id.as_deref().filter(|user| !user.is_empty()) {
                if owner_is(context, from_user) {
                    send_chunks(
                        client, account, token,
                        state.context_tokens.get(from_user).map(String::as_str),
                        from_user,
                        "我现在还看不懂图片和文件，发文字或语音（会自动转文字）就好。",
                    )
                    .await;
                }
            }
        }
        return;
    }
    let Some(from_user) = message.from_user_id.filter(|user| !user.is_empty()) else {
        return;
    };
    if let Some(context_token) = message.context_token.filter(|token| !token.is_empty()) {
        state.context_tokens.insert(from_user.clone(), context_token);
        save_state(&context.data_dir, state);
    }
    // 日志只记长度不记内容：owner 的私聊内容不该进诊断文件。
    diag(&format!(
        "inbound from={}*** len={}",
        masked_id(&from_user),
        text.chars().count()
    ));

    // 白名单：扫码登录用户自动配对；否则首个发消息的用户配对为 owner；
    // 其余用户只回一次拒绝提示。
    let owner = {
        let settings = context.provider.settings.lock().expect("provider settings lock");
        settings.wechat.owner_user_id.clone()
    };
    let owner = match owner {
        Some(owner) if owner == from_user => owner,
        Some(_) => {
            if !state.rejected_notified.contains(&from_user) {
                state.rejected_notified.push(from_user.clone());
                save_state(&context.data_dir, state);
                send_chunks(
                    client, account, token,
                    state.context_tokens.get(&from_user).map(String::as_str),
                    &from_user,
                    "唔……这个 AI 助手是老师私人配对的，暂时不能回复其他人哦。",
                )
                .await;
            }
            return;
        }
        None => {
            // 配对资格：扫码登录账号本人（ilink_user_id）直接绑定；
            // 登录时未拿到 user_id 才退回「首条消息自动配对」。
            let login_user = load_account(&context.data_dir).and_then(|account| account.user_id);
            let eligible = login_user.as_ref().map(|user| user == &from_user).unwrap_or(true);
            if !eligible {
                diag(&format!("rejected pairing attempt from {}", masked_id(&from_user)));
                return;
            }
            let updated = {
                let settings = context.provider.settings.lock().expect("provider settings lock");
                let mut updated = settings.clone();
                updated.wechat.owner_user_id = Some(from_user.clone());
                updated
            };
            if let Err(error) = context.provider.persist_settings(updated) {
                diag(&format!("pairing persist failed: {error}"));
                return;
            }
            send_chunks(
                client, account, token,
                state.context_tokens.get(&from_user).map(String::as_str),
                &from_user,
                "配对成功！从现在开始我就是你的桌面搭档啦，直接发消息就行。",
            )
            .await;
            from_user.clone()
        }
    };
    debug_assert_eq!(owner, from_user);

    send_typing(client, account, token, &from_user, true).await;
    let reply = match bridge_chat(context, &from_user, &text).await {
        Ok(reply) if !reply.trim().is_empty() => reply,
        Ok(_) => "（这轮没有产出回复，请再发一次试试。）".to_string(),
        Err(error) => {
            diag(&format!("bridge chat failed: {error}"));
            super::friendly_bridge_error(&error)
        }
    };
    // 停止信号（解绑/关通道）后不再发出回复：处理可能耗时数分钟，
    // 凭据可能已被删除，继续发送既无意义也可能用失效会话。
    if *stop.borrow() {
        return;
    }
    let reply = super::clean_bridge_reply(&reply);
    send_chunks(
        client, account, token,
        state.context_tokens.get(&from_user).map(String::as_str),
        &from_user,
        &reply,
    )
    .await;
    send_typing(client, account, token, &from_user, false).await;
}

/// id 脱敏展示（前 8 字符；按字符切片避免多字节边界 panic）。
fn masked_id(id: &str) -> String {
    id.chars().take(8).collect::<String>() + "***"
}

/// 消息是否含图片(2)/文件(4)/视频(5)项（语音(3)已由服务端转文字，不算媒体）。
fn has_media(message: &ILinkMessage) -> bool {
    message
        .item_list
        .as_deref()
        .map(|items| {
            items
                .iter()
                .any(|item| matches!(item.item_type, Some(2) | Some(4) | Some(5)))
        })
        .unwrap_or(false)
}

/// 该用户是否为当前已配对的 owner。
fn owner_is(context: &WeChatBotContext, user_id: &str) -> bool {
    context
        .provider
        .settings
        .lock()
        .expect("provider settings lock")
        .wechat
        .owner_user_id
        .as_deref()
        == Some(user_id)
}

/// 桥接到主 Agent：每用户一条持久会话（key=wechat-{user}），同步等待完成通知拿回复。
async fn bridge_chat(
    context: &WeChatBotContext,
    user_id: &str,
    text: &str,
) -> Result<String, String> {
    let storage = {
        let storage_state = context.app.state::<crate::StorageState>();
        storage_state.0.as_ref().map_err(Clone::clone)?.clone()
    };
    // 微信会话同样注册完整工具集（化身/编码委派），否则模型只能纯聊天。
    let codex = context
        .app
        .state::<std::sync::Arc<crate::codex::CodexManager>>()
        .inner()
        .clone();
    let minecraft_manager = context
        .app
        .state::<std::sync::Arc<crate::minecraft::MinecraftManager>>()
        .inner()
        .clone();
    let config = crate::agent_config(
        &context.provider,
        storage,
        None,
        Some(codex),
        Some(minecraft_manager),
    )?;
    let engine = crate::agent::AgentEngine::new(
        context.app.clone(),
        config,
        context.agent_state.clone(),
        context.mcp.clone(),
    );
    let key = format!("wechat-{user_id}");
    let tagged = format!("[来源：微信 | 用户：{user_id}]\n{text}");
    // 先订阅再提交，防快完成丢通知。
    let mut receiver = context.agent_state.completion_tx.subscribe();
    let conversation_id = engine.submit(key, tagged, text.to_string()).await?;
    let deadline = std::time::Instant::now() + REPLY_WAIT_TIMEOUT;
    loop {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            return Err("等待回复超时（5 分钟）。".to_string());
        }
        match tokio::time::timeout(remaining, receiver.recv()).await {
            Ok(Ok(notice)) if notice.conversation_id == conversation_id => {
                return match notice.status.as_str() {
                    "completed" => Ok(notice.text),
                    "interrupted" => Ok(format!("（回复被中断）{}", notice.text)),
                    _ => Err("本轮处理失败，请稍后再试。".to_string()),
                };
            }
            Ok(Ok(_)) => continue, // 其它会话的完成通知
            Ok(Err(tokio::sync::broadcast::error::RecvError::Lagged(_))) => continue,
            Ok(Err(tokio::sync::broadcast::error::RecvError::Closed)) => {
                return Err("回复通道已关闭。".to_string())
            }
            Err(_) => return Err("等待回复超时（5 分钟）。".to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_message_prefers_newline_boundaries() {
        let short = "短消息";
        assert_eq!(split_message(short), vec![short.to_string()]);
        let long_body = "行\n".repeat(3000);
        let chunks = split_message(&long_body);
        assert!(chunks.len() > 1);
        for chunk in &chunks {
            assert!(chunk.chars().count() <= MAX_MESSAGE_CHARS);
        }
        let rejoined: String = chunks.join("");
        assert_eq!(rejoined.replace('\n', "").len(), long_body.replace('\n', "").len());
    }

    #[test]
    fn extract_text_combines_text_and_voice_transcript() {
        let message = ILinkMessage {
            from_user_id: Some("u1".to_string()),
            context_token: None,
            message_type: Some(1),
            message_state: Some(2),
            item_list: Some(vec![
                ILinkItem {
                    item_type: Some(1),
                    text_item: Some(ILinkText { text: Some("你好".to_string()) }),
                    voice_item: None,
                },
                ILinkItem {
                    item_type: Some(3),
                    text_item: None,
                    voice_item: Some(ILinkText { text: Some("语音内容".to_string()) }),
                },
            ]),
        };
        let text = extract_text(&message);
        assert!(text.contains("你好"));
        assert!(text.contains("语音内容"));
    }

    #[test]
    fn qr_data_url_produces_svg() {
        let url = qr_data_url("https://example.com/qr").expect("qr");
        assert!(url.starts_with("data:image/svg+xml;base64,"));
    }
}
