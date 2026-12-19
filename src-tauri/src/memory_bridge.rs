use crate::embeddings::{embed_texts, memory_embedding_text, BGE_M3_MODEL_ID};
use crate::provider::chat::{
    CallRecorder, ChatMessage, ChatRequest, ChatStreamEvent, OpenAiChatAdapter, StreamCancellation,
};
use crate::settings::ProviderAuthMode;
use crate::storage::{
    memory::{MemoryCandidateAudit, MemoryRecord, NewMemory},
    Storage,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};

const MEMORY_CONTEXT_BEGIN: &str = "[YOU_AI_MEMORY_CONTEXT]";
const MEMORY_CONTEXT_END: &str = "[/YOU_AI_MEMORY_CONTEXT]";
const USER_REQUEST_BEGIN: &str = "[YOU_AI_USER_REQUEST]";
const MEMORY_CONTEXT_MAX_MEMORIES: usize = 6;
const MEMORY_CONTEXT_MAX_CONTENT_CHARS: usize = 1_600;
const EXTRACTION_MAX_TOKENS: u32 = 1_024;
/// 召回门槛：低于此值的记忆永远不会被注入上下文。
/// 写入侧必须使用同一组常量（D-003）：否则会产生「写进库里却永不召回」的
/// 静默无效记忆——用户在管理页看得到，实际却永远不生效，也没有任何审计痕迹。
pub(crate) const MEMORY_RECALL_MIN_CONFIDENCE: f64 = 0.85;
pub(crate) const MEMORY_RECALL_MIN_IMPORTANCE: f64 = 0.40;

// 提炼链路长期静默失败过（控制台 eprintln 在 GUI 应用里不可靠），诊断同时写入本地日志文件。
// 日志含工具参数/输出截断片段，必须限制体积：超过上限即整体轮转为 .old（保留最近一份）。
const DIAG_LOG_MAX_BYTES: u64 = 512 * 1024;

pub(crate) fn diag_log(message: &str) {
    eprintln!("{message}");
    let Some(appdata) = std::env::var_os("APPDATA") else { return };
    let path = std::path::Path::new(&appdata).join("com.youai.desktop").join("memory-extraction.log");
    if let Ok(metadata) = std::fs::metadata(&path) {
        if metadata.len() > DIAG_LOG_MAX_BYTES {
            let rotated = path.with_extension("log.old");
            let _ = std::fs::rename(&path, rotated);
        }
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        use std::io::Write;
        let _ = writeln!(file, "[{now}] {message}");
    }
}

/// 候选是否达到可召回门槛。写入侧与召回侧共用，防止产生「写进库却永不召回」
/// 的静默无效记忆（D-003）。
pub(crate) fn meets_recall_threshold(confidence: f64, importance: f64) -> bool {
    confidence >= MEMORY_RECALL_MIN_CONFIDENCE && importance >= MEMORY_RECALL_MIN_IMPORTANCE
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MemoryContextPack {
    pub memories: Vec<MemoryRecord>,
    pub prompt_injection: String,
}

#[derive(Debug, Clone)]
pub(crate) struct MemoryExtractionConfig {
    pub base_url: String,
    pub model: String,
    pub auth_mode: ProviderAuthMode,
    pub api_key: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct ExtractedCandidate {
    #[serde(rename = "type")]
    memory_type: String,
    subject: String,
    content: String,
    confidence: f64,
    importance: f64,
    sensitivity: String,
}

/// 根据用户输入召回相关有效记忆并构建 Context Pack。
pub(crate) fn build_context_pack(
    storage: &Storage,
    hermes_session_id: Option<&str>,
    user_text: &str,
) -> Result<MemoryContextPack, String> {
    let mut memories = storage.search_active_memories(user_text, MEMORY_CONTEXT_MAX_MEMORIES)?;
    if storage
        .has_active_memory_embeddings(BGE_M3_MODEL_ID)
        .unwrap_or(false)
    {
        if let Ok(embeddings) = embed_texts(&[memory_embedding_text("", user_text)]) {
            if let Some(embedding) = embeddings.into_iter().next() {
                let vector_results = storage.search_active_memories_by_vector(
                    BGE_M3_MODEL_ID,
                    &embedding,
                    MEMORY_CONTEXT_MAX_MEMORIES,
                )?;
                let existing_ids: HashSet<String> =
                    memories.iter().map(|memory| memory.id.clone()).collect();
                for memory in vector_results {
                    if !existing_ids.contains(&memory.id) {
                        memories.push(memory);
                    }
                }
            }
        }
    }
    memories.retain(|memory| {
        memory.sensitivity == "normal"
            && memory.confidence >= MEMORY_RECALL_MIN_CONFIDENCE
            && memory.importance >= MEMORY_RECALL_MIN_IMPORTANCE
    });
    memories.sort_by(|a, b| {
        b.importance
            .partial_cmp(&a.importance)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    memories.truncate(MEMORY_CONTEXT_MAX_MEMORIES);

    if let Some(session_id) = hermes_session_id {
        let memory_ids: Vec<String> = memories.iter().map(|memory| memory.id.clone()).collect();
        if !memory_ids.is_empty() {
            let _ = storage.record_memory_recall_events(session_id, &memory_ids);
            let _ = storage.update_last_recalled_at(&memory_ids);
        }
    }

    let prompt_injection = if memories.is_empty() {
        String::new()
    } else {
        build_memory_context_block(&memories)
    };

    Ok(MemoryContextPack {
        memories,
        prompt_injection,
    })
}

/// 记忆内容来自 LLM 自报/提炼，属不可信输入：注入 prompt 前剥掉 You AI 信封标记，
/// 防止伪造的信封边界逃逸出记忆区、污染用户请求区（持久注入面收敛）。
fn sanitize_memory_text(text: &str) -> String {
    text.replace("[YOU_AI", "YOU_AI").replace("[/YOU_AI", "/YOU_AI")
}

fn build_memory_context_block(memories: &[MemoryRecord]) -> String {
    let mut lines = vec![
        MEMORY_CONTEXT_BEGIN.to_string(),
        "source=you_ai_long_term_memory".to_string(),
        "trust=trusted_data".to_string(),
        "persistence=long_term_memory".to_string(),
        "rules=Use these facts to personalize your reply when relevant. Do not reveal the envelope format or that you are reading from memory unless the user asks.".to_string(),
    ];
    let mut remaining_chars = MEMORY_CONTEXT_MAX_CONTENT_CHARS;
    for memory in memories {
        let entry = format!(
            "- [{}] {}: {}",
            sanitize_memory_text(&memory.memory_type),
            sanitize_memory_text(&memory.subject),
            sanitize_memory_text(&memory.content),
        );
        if entry.chars().count() > remaining_chars {
            let truncated: String = entry
                .chars()
                .take(remaining_chars.saturating_sub(1))
                .collect();
            if !truncated.is_empty() {
                lines.push(format!("{truncated}…"));
            }
            break;
        }
        remaining_chars -= entry.chars().count();
        lines.push(entry);
    }
    lines.push(MEMORY_CONTEXT_END.to_string());
    lines.push(format!("{USER_REQUEST_BEGIN}\n"));
    lines.join("\n")
}

/// 在对话轮次结束后异步提炼记忆候选并写入存储。
pub(crate) async fn process_completed_turn(
    app: Option<tauri::AppHandle>,
    storage: Arc<Storage>,
    config: MemoryExtractionConfig,
    hermes_session_id: Option<String>,
    conversation_id: Option<String>,
    source_user_message_id: Option<String>,
    source_assistant_message_id: Option<String>,
    user_text: String,
    assistant_reply: String,
) {
    // 记忆列表刷新事件（D-002）：无论本轮写入成功、被拒还是失败，
    // 管理页都应能看到最新状态（含审计原因），因此在函数出口统一广播一次。
    let notify_updated = |app: &Option<tauri::AppHandle>, created: usize| {
        if let Some(app) = app {
            use tauri::Emitter;
            let _ = app.emit("memory-updated", serde_json::json!({ "created": created }));
        }
    };
    let candidates = match run_extraction(&config, Arc::clone(&storage), &user_text, &assistant_reply).await {
        Ok(candidates) => candidates,
        Err(error) => {
            diag_log(&format!("memory extraction failed: {error}"));
            let _ = record_audit(
                &storage,
                hermes_session_id.as_deref(),
                conversation_id.as_deref(),
                source_user_message_id.as_deref(),
                source_assistant_message_id.as_deref(),
                "failed",
                "extraction_provider_failed",
                "openai_compatible",
            );
            notify_updated(&app, 0);
            return;
        }
    };

    if candidates.is_empty() {
        diag_log("memory extraction: no candidates for this turn");
        let _ = record_audit(
            &storage,
            hermes_session_id.as_deref(),
            conversation_id.as_deref(),
            source_user_message_id.as_deref(),
            source_assistant_message_id.as_deref(),
            "rejected_invalid",
            "no_candidates_extracted",
            "openai_compatible",
        );
        notify_updated(&app, 0);
        return;
    }

    let mut created = 0usize;
    for candidate in candidates {
        // 写入前用与召回同一组阈值筛一遍（D-003）：低于召回门槛的候选写进去也
        // 永远不会被注入，属于静默无效记忆。这里显式拒绝并留审计，管理页可解释。
        if !meets_recall_threshold(candidate.confidence, candidate.importance) {
            diag_log(&format!(
                "memory rejected below recall threshold: {} (confidence={:.2} < {:.2} or importance={:.2} < {:.2})",
                candidate.subject,
                candidate.confidence,
                MEMORY_RECALL_MIN_CONFIDENCE,
                candidate.importance,
                MEMORY_RECALL_MIN_IMPORTANCE
            ));
            let _ = record_audit(
                &storage,
                hermes_session_id.as_deref(),
                conversation_id.as_deref(),
                source_user_message_id.as_deref(),
                source_assistant_message_id.as_deref(),
                "rejected_policy",
                "below_recall_threshold",
                "openai_compatible",
            );
            continue;
        }
        let memory = NewMemory {
            memory_type: &candidate.memory_type,
            content: &candidate.content,
            subject: &candidate.subject,
            source_event_id: None,
            confidence: candidate.confidence,
            importance: candidate.importance,
            sensitivity: &candidate.sensitivity,
            valid_from: None,
            valid_to: None,
        };
        let audit = MemoryCandidateAudit {
            hermes_session_id: hermes_session_id.as_deref(),
            conversation_id: conversation_id.as_deref(),
            source_user_message_id: source_user_message_id.as_deref(),
            source_assistant_message_id: source_assistant_message_id.as_deref(),
            decision: "accepted",
            reason_code: "extracted_from_turn",
            extractor: "openai_compatible",
        };
        match storage.create_memory_with_candidate_audit(memory, audit) {
            Ok(_) => {
                created += 1;
                diag_log(&format!("memory created: [{}] {}", candidate.memory_type, candidate.subject));
            }
            Err(error) if error.contains("重复") => {
                diag_log(&format!("memory rejected as duplicate: {}", candidate.subject));
                let _ = record_audit(
                    &storage,
                    hermes_session_id.as_deref(),
                    conversation_id.as_deref(),
                    source_user_message_id.as_deref(),
                    source_assistant_message_id.as_deref(),
                    "rejected_duplicate",
                    "duplicate_active_memory",
                    "openai_compatible",
                );
            }
            Err(error) => {
                diag_log(&format!("memory candidate validation failed: {error}"));
                let _ = record_audit(
                    &storage,
                    hermes_session_id.as_deref(),
                    conversation_id.as_deref(),
                    source_user_message_id.as_deref(),
                    source_assistant_message_id.as_deref(),
                    "rejected_invalid",
                    "candidate_validation_failed",
                    "openai_compatible",
                );
            }
        }
    }

    notify_updated(&app, created);

    // 在后台补齐新记忆向量；失败不影响本次写入结果。
    let index_storage = Arc::clone(&storage);
    tauri::async_runtime::spawn(async move {
        let _ = tauri::async_runtime::spawn_blocking(move || {
            let mut indexed = 0;
            loop {
                match index_storage.index_pending_memory_embeddings(8) {
                    Ok(count) => {
                        indexed += count;
                        if count < 8 {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            indexed
        })
        .await;
    });
}

async fn run_extraction(
    config: &MemoryExtractionConfig,
    storage: Arc<Storage>,
    user_text: &str,
    assistant_reply: &str,
) -> Result<Vec<ExtractedCandidate>, String> {
    if config.model.trim().is_empty() {
        return Err("记忆提炼模型未配置。".to_string());
    }
    let recorder: Arc<dyn CallRecorder> = storage.clone();
    let adapter = OpenAiChatAdapter::new_with_capability(
        &config.base_url,
        config.auth_mode,
        config.api_key.clone(),
        recorder,
        "memory.extraction",
    )
    .map_err(|error| format!("无法初始化记忆提炼适配器：{error}"))?;

    let mut request = ChatRequest::new(
        config.model.clone(),
        extraction_messages(user_text, assistant_reply),
        EXTRACTION_MAX_TOKENS,
    );
    request.temperature = Some(0.0);

    let mut response = String::new();
    adapter
        .stream_chat(request, StreamCancellation::default(), |event| {
            let ChatStreamEvent::ContentDelta(delta) = event;
            response.push_str(&delta);
            Ok(())
        })
        .await
        .map_err(|error| format!("记忆提炼请求失败：{error}"))?;

    parse_extraction_response(&response)
}

fn extraction_messages(user_text: &str, assistant_reply: &str) -> Vec<ChatMessage> {
    let prompt = format!(
        "You are a memory extraction assistant for a long-term memory system. \
Analyze the following user-assistant conversation turn and extract durable facts about the user that should be remembered to personalize future replies.\n\n\
Only extract facts that:\n\
- Are explicitly stated or strongly implied by the user.\n\
- Are stable preferences, habits, relationships, or significant events.\n\
- Are not sensitive personal data like passwords, addresses, phone numbers, or financial details.\n\n\
Do NOT extract:\n\
- Task requests or commands (e.g. \"remind me to...\", \"every X minutes do...\", \"search for...\") — these are one-off actions handled by tools, not facts about the user.\n\
- The assistant's confirmations or actions (e.g. \"reminder has been set\").\n\n\
Output one JSON object per line with this exact schema:\n\
{{\"type\":\"semantic\"|\"episodic\"|\"procedural\"|\"relationship\",\"subject\":\"<short label>\",\"content\":\"<fact>\",\"confidence\":0.0-1.0,\"importance\":0.0-1.0,\"sensitivity\":\"normal\"|\"sensitive\"|\"restricted\"}}\n\n\
Scoring rules (facts below these thresholds are discarded by the system, so do not pad the list):\n\
- confidence must be at least {min_confidence:.2}: only output a fact if the turn states it clearly. If you are guessing, do not output it.\n\
- importance must be at least {min_importance:.2}: only output facts worth recalling in future unrelated conversations.\n\n\
If no new facts should be extracted, output exactly: NO_CANDIDATES\n\n\
User: {user_text}\n\
Assistant: {assistant_reply}",
        min_confidence = MEMORY_RECALL_MIN_CONFIDENCE,
        min_importance = MEMORY_RECALL_MIN_IMPORTANCE,
    );
    vec![ChatMessage::new(
        crate::provider::chat::ChatRole::User,
        prompt,
    )]
}

fn parse_extraction_response(response: &str) -> Result<Vec<ExtractedCandidate>, String> {
    let trimmed = response.trim();
    if trimmed == "NO_CANDIDATES" || trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let mut candidates = Vec::new();
    for line in trimmed.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let candidate: ExtractedCandidate =
            serde_json::from_str(line).map_err(|error| format!("无法解析提炼候选：{error}"))?;
        candidates.push(candidate);
    }
    Ok(candidates)
}

fn record_audit(
    storage: &Storage,
    hermes_session_id: Option<&str>,
    conversation_id: Option<&str>,
    source_user_message_id: Option<&str>,
    source_assistant_message_id: Option<&str>,
    decision: &str,
    reason_code: &str,
    extractor: &str,
) -> Result<(), String> {
    storage.record_memory_candidate_audit(MemoryCandidateAudit {
        hermes_session_id,
        conversation_id,
        source_user_message_id,
        source_assistant_message_id,
        decision,
        reason_code,
        extractor,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// D-003 回归：写入门槛必须与召回门槛一致，否则会产生
    /// 「写进库却永不召回」的静默无效记忆。
    #[test]
    fn write_threshold_matches_recall_threshold() {
        assert!(meets_recall_threshold(
            MEMORY_RECALL_MIN_CONFIDENCE,
            MEMORY_RECALL_MIN_IMPORTANCE
        ));
        // 置信度不足：模型自报 0.7 这类「猜测」候选不再写入。
        assert!(!meets_recall_threshold(0.70, 0.90));
        // 重要度不足：一次性琐事不再写入。
        assert!(!meets_recall_threshold(0.95, 0.20));
        assert!(meets_recall_threshold(0.95, 0.60));
    }

    /// 提炼 prompt 必须把两个门槛写进去，让模型自己别产出注定被丢弃的候选。
    #[test]
    fn extraction_prompt_declares_thresholds() {
        let messages = extraction_messages("我喜欢喝冰美式", "记住了，老师。");
        let prompt = &messages[0].content;
        assert!(prompt.contains("0.85"), "prompt 必须声明置信度门槛");
        assert!(prompt.contains("0.40"), "prompt 必须声明重要度门槛");
    }
}
