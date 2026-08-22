//! 移动通道桥接：外部平台消息 → 主 Agent 会话 → 回复路由回来源平台。

pub(crate) mod wechat;

use std::sync::Mutex;

/// 桥接回复清洗：主 Agent 按 SOUL 规则输出的桌面专用控制标记
/// （[YOU_AI_SPEECH]播报[/YOU_AI_SPEECH]、[YOU_AI_EXPRESSION]key[/YOU_AI_EXPRESSION]）
/// 只应被桌面前端消费；发往微信/游戏聊天栏等纯文本渠道前必须剥除，
/// 否则播报文案会与正文重复、标记字面量裸露。
/// 同时做 Markdown 降级：微信/游戏聊天栏不渲染 MD，粗体/代码围栏/
/// 链接包装等符号必须转为可读纯文本。
pub(crate) fn clean_bridge_reply(raw: &str) -> String {
    // 模型偶发连字符变体（与前端 normalizeSpeechMarkerText 同规则）。
    let text = raw.replace("YOU_AI-SPEECH", "YOU_AI_SPEECH");
    let text = strip_expression_markers(&text);

    // 开头带完整 SPEECH 标记时：有正文只保留正文（与桌面显示语义一致，
    // 播报文案通常就是正文首句的同义复述）；正文为空则退回播报文案。
    let cleaned = if let Some(rest) = text.trim_start().strip_prefix("[YOU_AI_SPEECH]") {
        match rest.find("[/YOU_AI_SPEECH]") {
            Some(close) => {
                let speech = &rest[..close];
                let body = rest[close + "[/YOU_AI_SPEECH]".len()..].trim();
                if body.is_empty() {
                    speech.to_string()
                } else {
                    body.to_string()
                }
            }
            None => rest.to_string(),
        }
    } else {
        text
    };

    // 兜底剥残留标记字面量（未闭合、写错位置等），再做 Markdown 降级。
    let stripped = cleaned
        .replace("[YOU_AI_SPEECH]", "")
        .replace("[/YOU_AI_SPEECH]", "");
    demote_markdown(&stripped).trim().to_string()
}

/// Markdown → 纯文本降级（面向微信/游戏聊天栏这类不渲染 MD 的渠道）。
/// 只处理模型高频产出的形态，不求全覆盖：围栏代码块、行内代码、
/// 粗斜体符号、链接包装、标题井号、无序列表符、多余空行。
fn demote_markdown(text: &str) -> String {
    // 1) 围栏代码块：```lang … ``` → 保留代码体（去围栏行），前后留空行。
    let mut result = String::with_capacity(text.len());
    let mut in_fence = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            if in_fence {
                in_fence = false;
                result.push('\n');
            } else {
                in_fence = true;
                result.push_str("\n");
            }
            continue;
        }
        result.push_str(line);
        result.push('\n');
    }
    let mut value = result;

    // 2) 行内 `code` → code（成对反引号剥壳）。
    value = strip_inline_pairs(&value, '`');

    // 3) 链接 [text](url)：text 与 url 不同 → 「text（url）」，相同/空 text → url。
    value = demote_links(&value);

    // 4) 粗体/斜体符号：**x** __x__ *x* _x_ → x。
    value = value.replace("**", "").replace("__", "");

    // 5) 标题井号与无序列表符。
    let mut lines_out: Vec<String> = Vec::new();
    let mut blank_run = 0usize;
    for line in value.lines() {
        let trimmed = line.trim_start();
        let transformed = if trimmed.starts_with('#') {
            trimmed.trim_start_matches('#').trim_start().to_string()
        } else if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
            format!("• {}", &trimmed[2..])
        } else {
            line.to_string()
        };
        // 压缩 3 行以上连续空白为 1 个空行（聊天窗口阅读节奏）。
        if transformed.trim().is_empty() {
            blank_run += 1;
            if blank_run <= 1 {
                lines_out.push(String::new());
            }
        } else {
            blank_run = 0;
            lines_out.push(transformed);
        }
    }
    lines_out.join("\n")
}

/// 成对剥除包裹字符（行内代码反引号）：`x` → x。
fn strip_inline_pairs(text: &str, marker: char) -> String {
    let mut result = String::with_capacity(text.len());
    let mut inside = false;
    for ch in text.chars() {
        if ch == marker {
            inside = !inside;
        } else {
            result.push(ch);
        }
    }
    // 未闭合的孤立标记不影响输出（已被丢弃）。
    result
}

/// [text](url) → 纯文本形式。
fn demote_links(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'[' {
            if let Some(close) = text[i + 1..].find(']') {
                let text_end = i + 1 + close;
                if text[text_end..].starts_with("](") {
                    if let Some(paren_close) = text[text_end + 2..].find(')') {
                        let url_end = text_end + 2 + paren_close;
                        let label = &text[i + 1..text_end];
                        let url = &text[text_end + 2..url_end];
                        if label.trim().is_empty() || label.trim() == url.trim() {
                            result.push_str(url);
                        } else {
                            result.push_str(label);
                            result.push_str("（");
                            result.push_str(url);
                            result.push('）');
                        }
                        i = url_end + 1;
                        continue;
                    }
                }
            }
        }
        // 按 UTF-8 字符边界推进。
        let ch_len = utf8_len(bytes[i]);
        result.push_str(&text[i..i + ch_len]);
        i += ch_len;
    }
    result
}

fn utf8_len(first_byte: u8) -> usize {
    match first_byte {
        b if b < 0x80 => 1,
        b if b >> 5 == 0b110 => 2,
        b if b >> 4 == 0b1110 => 3,
        _ => 4,
    }
}

/// 桥接错误人话化：Provider 原始错误（英文堆栈式）不该原样发给微信用户。
pub(crate) fn friendly_bridge_error(error: &str) -> String {
    let lowered = error.to_lowercase();
    if lowered.contains("401") || lowered.contains("invalid api key") || lowered.contains("unauthorized") {
        return "唔，AI 服务的密钥失效了……请在电脑端设置里更新 API 密钥后，再给我发一次消息。".to_string();
    }
    if lowered.contains("429") || lowered.contains("rate limit") || lowered.contains("限流") {
        return "AI 服务这会儿被限流了，请稍等一两分钟再发我试试。".to_string();
    }
    if lowered.contains("超时") || lowered.contains("timeout") || lowered.contains("timed out") {
        return "AI 服务响应超时了，可能是网络波动，请稍后再发一次。".to_string();
    }
    if lowered.contains("正在处理中") {
        return "上一条还在处理中，请等我回完再发新的哦。".to_string();
    }
    if lowered.contains("dns") || lowered.contains("connection") || lowered.contains("连接") {
        return "连接 AI 服务失败了，请检查电脑端网络后再试。".to_string();
    }
    format!(
        "处理时出了点问题：{}",
        error.chars().take(120).collect::<String>()
    )
}

fn strip_expression_markers(text: &str) -> String {
    let open = "[YOU_AI_EXPRESSION]";
    let close = "[/YOU_AI_EXPRESSION]";
    let mut result = String::with_capacity(text.len());
    let mut remaining = text;
    loop {
        match remaining.find(open) {
            Some(start) => {
                result.push_str(&remaining[..start]);
                let after = &remaining[start..];
                match after.find(close) {
                    Some(close_offset) => {
                        remaining = &after[close_offset + close.len()..];
                    }
                    None => {
                        // 未闭合：跳过孤立的开头标记，其余保留。
                        result.push_str(&after[open.len()..]);
                        break;
                    }
                }
            }
            None => {
                result.push_str(remaining);
                break;
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::clean_bridge_reply;

    #[test]
    fn strips_speech_marker_and_keeps_body_only() {
        let reply = "[YOU_AI_SPEECH]老师，你好呀。[/YOU_AI_SPEECH]这么晚了还没睡吗？";
        assert_eq!(clean_bridge_reply(reply), "这么晚了还没睡吗？");
    }

    #[test]
    fn falls_back_to_speech_when_body_empty() {
        let reply = "[YOU_AI_SPEECH]晚安，老师。[/YOU_AI_SPEECH]";
        assert_eq!(clean_bridge_reply(reply), "晚安，老师。");
    }

    #[test]
    fn strips_expression_and_residual_literals() {
        let reply = "[YOU_AI_EXPRESSION]wink[/YOU_AI_EXPRESSION]好哒[YOU_AI_SPEECH]";
        assert_eq!(clean_bridge_reply(reply), "好哒");
    }

    #[test]
    fn normalizes_hyphen_variant() {
        let reply = "[YOU_AI-SPEECH]在的[/YOU_AI-SPEECH]怎么了？";
        assert_eq!(clean_bridge_reply(reply), "怎么了？");
    }

    #[test]
    fn plain_text_untouched() {
        assert_eq!(super::clean_bridge_reply("普通回复"), "普通回复");
    }

    #[test]
    fn demotes_bold_inline_code_and_headings() {
        let reply = super::clean_bridge_reply("**重点**：用 `cargo test` 验证\n## 标题\n- 项目甲\n- 项目乙");
        assert!(reply.contains("重点"));
        assert!(!reply.contains("**"));
        assert!(reply.contains("cargo test"));
        assert!(!reply.contains('`'));
        assert!(!reply.contains("##"));
        assert!(reply.contains("• 项目甲"));
    }

    #[test]
    fn demotes_fenced_code_block() {
        let reply = super::clean_bridge_reply("这样写：\n```rust\nfn main() {}\n```\n完成");
        assert!(!reply.contains("```"));
        assert!(reply.contains("fn main() {}"));
        assert!(reply.contains("完成"));
    }

    #[test]
    fn demotes_links_with_label() {
        let reply = super::clean_bridge_reply("见 [TechCrunch 报道](https://example.com/a) 与 <https://plain.example.com>");
        assert!(reply.contains("TechCrunch 报道（https://example.com/a）"));
        assert!(!reply.contains("](http"));
    }

    #[test]
    fn collapses_blank_runs() {
        let reply = super::clean_bridge_reply("甲\n\n\n\n乙");
        assert_eq!(reply, "甲\n\n乙");
    }

    #[test]
    fn friendly_error_translates_auth_failure() {
        let message = super::friendly_bridge_error(
            "CompletionError: ProviderError: Invalid status code 401 Unauthorized with message: {\"type\":\"error\"}",
        );
        assert!(message.contains("密钥失效"));
        assert!(!message.contains("CompletionError"));
    }

    #[test]
    fn friendly_error_falls_back_to_truncated_original() {
        let message = super::friendly_bridge_error("某种未知错误 ABCDEFGHIJKLMNOPQRSTUVWXYZ");
        assert!(message.contains("处理时出了点问题"));
    }
}

struct WeChatSlot {
    stop: tokio::sync::watch::Sender<bool>,
    status: std::sync::Arc<Mutex<String>>,
}

/// 桥接管理器（Tauri State）：当前仅微信 iLink，后续平台在此扩展。
pub(crate) struct BridgeManager {
    wechat: Mutex<Option<WeChatSlot>>,
}

impl BridgeManager {
    pub(crate) fn new() -> Self {
        Self {
            wechat: Mutex::new(None),
        }
    }

    pub(crate) fn is_wechat_online(&self) -> bool {
        self.wechat.lock().expect("bridge lock").is_some()
    }

    pub(crate) fn wechat_status(&self) -> Option<String> {
        self.wechat
            .lock()
            .expect("bridge lock")
            .as_ref()
            .map(|slot| slot.status.lock().expect("wechat status lock").clone())
    }

    pub(crate) fn register_wechat(
        &self,
        stop: tokio::sync::watch::Sender<bool>,
        status: std::sync::Arc<Mutex<String>>,
    ) {
        *self.wechat.lock().expect("bridge lock") = Some(WeChatSlot { stop, status });
    }

    pub(crate) fn stop_wechat(&self) {
        if let Some(slot) = self.wechat.lock().expect("bridge lock").take() {
            let _ = slot.stop.send(true);
        }
    }
}
