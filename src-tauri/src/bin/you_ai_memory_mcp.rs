use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::sync::Arc;
use you_ai_lib::embeddings::{embed_texts, memory_embedding_text, BGE_M3_MODEL_ID};
use you_ai_lib::storage::memory::{MemoryCandidateAudit, MemoryRecord, NewMemory};
use you_ai_lib::storage::Storage;

const SERVER_NAME: &str = "you-ai-memory";
const SERVER_VERSION: &str = "0.1.0";
const SEARCH_MIN_CONFIDENCE: f64 = 0.85;
const SEARCH_MIN_IMPORTANCE: f64 = 0.40;
const MAX_RESULT_CHARS: usize = 2_000;

// 与 ChatPanel 发送前召回（memory_bridge::build_context_pack）完全同源的治理规则：
// 关键词 FTS + BGE 向量融合召回，敏感度 normal、置信度/重要度过阈值，按重要度排序。
fn governed_search(storage: &Storage, query: &str, limit: usize) -> Result<Vec<MemoryRecord>, String> {
    let mut memories = storage.search_active_memories(query, limit)?;
    if storage
        .has_active_memory_embeddings(BGE_M3_MODEL_ID)
        .unwrap_or(false)
    {
        if let Ok(embeddings) = embed_texts(&[memory_embedding_text("", query)]) {
            if let Some(embedding) = embeddings.into_iter().next() {
                let vector_results =
                    storage.search_active_memories_by_vector(BGE_M3_MODEL_ID, &embedding, limit)?;
                let existing: std::collections::HashSet<String> =
                    memories.iter().map(|memory| memory.id.clone()).collect();
                for memory in vector_results {
                    if !existing.contains(&memory.id) {
                        memories.push(memory);
                    }
                }
            }
        }
    }
    memories.retain(|memory| {
        memory.sensitivity == "normal"
            && memory.confidence >= SEARCH_MIN_CONFIDENCE
            && memory.importance >= SEARCH_MIN_IMPORTANCE
    });
    memories.sort_by(|a, b| {
        b.importance
            .partial_cmp(&a.importance)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    memories.truncate(limit);
    Ok(memories)
}

fn format_search_results(memories: &[MemoryRecord]) -> String {
    if memories.is_empty() {
        return "NO_MEMORIES_FOUND：没有符合治理阈值的相关长期记忆。".to_string();
    }
    let mut text = String::from("相关长期记忆（宿主 SQLCipher 存储，可信个性化数据）：\n");
    for memory in memories {
        let line = format!(
            "- [{}] {}: {}（置信度 {:.2} / 重要度 {:.2}）\n",
            memory.memory_type, memory.subject, memory.content, memory.confidence, memory.importance
        );
        if text.chars().count() + line.chars().count() > MAX_RESULT_CHARS {
            text.push_str("…（更多结果已截断，请缩小查询范围）\n");
            break;
        }
        text.push_str(&line);
    }
    text
}

fn tool_memory_search(storage: &Storage, arguments: &Value) -> Result<String, String> {
    let query = arguments
        .get("query")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| "缺少必需参数 query。".to_string())?;
    let limit = arguments
        .get("limit")
        .and_then(Value::as_u64)
        .map(|value| value.clamp(1, 10) as usize)
        .unwrap_or(6);
    let memories = governed_search(storage, query, limit)?;
    Ok(format_search_results(&memories))
}

fn tool_memory_save(storage: &Arc<Storage>, arguments: &Value) -> Result<String, String> {
    let memory_type = required_str(arguments, "memory_type")?;
    let subject = required_str(arguments, "subject")?;
    let content = required_str(arguments, "content")?;
    let confidence = optional_number(arguments, "confidence", 0.9)?;
    let importance = optional_number(arguments, "importance", 0.6)?;
    let sensitivity = arguments
        .get("sensitivity")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or("normal");

    let memory = NewMemory {
        memory_type,
        content,
        subject,
        source_event_id: None,
        confidence,
        importance,
        sensitivity,
        valid_from: None,
        valid_to: None,
    };
    let audit = MemoryCandidateAudit {
        hermes_session_id: None,
        conversation_id: None,
        source_user_message_id: None,
        source_assistant_message_id: None,
        // 审计表 extractor 有 DB 级 CHECK 约束（local_rule/mimo/openai_compatible），
        // MCP 来源用 local_rule 归档，真实来源体现在 reason_code。
        decision: "accepted",
        reason_code: "mcp_agent_save",
        extractor: "local_rule",
    };
    let record = storage
        .create_memory_with_candidate_audit(memory, audit)
        .map_err(|error| {
            if error.contains("重复") {
                "已存在相同内容的活跃记忆，未重复写入。".to_string()
            } else {
                format!("记忆写入未通过治理校验：{error}")
            }
        })?;

    // 内联补齐向量索引（单条记忆 BGE CPU 编码约秒级，远低于默认工具超时）。
    let index_storage = Arc::clone(storage);
    std::thread::spawn(move || loop {
        match index_storage.index_pending_memory_embeddings(8) {
            Ok(count) if count >= 8 => continue,
            _ => break,
        }
    });

    Ok(format!(
        "记忆已写入宿主长期存储：[{}] {}: {}（敏感度 {}，可在桌宠设置中纠正或彻底删除）",
        record.memory_type, record.subject, record.content, record.sensitivity
    ))
}

/// 用户要求忘记某事时调用：按查询定位唯一候选后彻底删除整条修订链
/// （正文/版本/审计/索引/向量，含删除审计元数据）。命中多条时不删，返回候选让调用方缩小范围。
/// 删除是高精度场景：只用关键词索引召回（不融合向量，避免相关度噪音挤掉目标），
/// 不做置信度/重要度门槛（用户要删的记忆可能低于召回阈值），agent 仍碰不到敏感级记忆。
fn tool_memory_delete(storage: &Storage, arguments: &Value) -> Result<String, String> {
    let query = required_str(arguments, "query")?;
    let mut memories = storage.search_active_memories(query, 4)?;
    memories.retain(|memory| memory.sensitivity == "normal");
    match memories.as_slice() {
        [] => Ok("没有找到匹配的长期记忆，未删除任何内容。".to_string()),
        [memory] => {
            let subject = memory.subject.clone();
            let content = memory.content.clone();
            let receipt = storage.hard_delete_memory_chain(&memory.id)?;
            let mut text = format!(
                "已彻底删除长期记忆：{}: {}（清除 {} 条记录与 {} 条修订，含关键词/向量索引）。",
                subject, content, receipt.deleted_item_count, receipt.deleted_version_count
            );
            if let Some(warning) = receipt.cleanup_warning {
                text.push_str(&format!("（{warning}）"));
            }
            Ok(text)
        }
        _ => {
            let mut text = String::from("匹配到多条记忆，未执行删除。请用更具体的描述重试：\n");
            for memory in memories {
                text.push_str(&format!("- [{}] {}: {}\n", memory.memory_type, memory.subject, memory.content));
            }
            Ok(text)
        }
    }
}

fn required_str<'a>(arguments: &'a Value, key: &str) -> Result<&'a str, String> {    arguments
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("缺少必需参数 {key}。"))
}

fn optional_number(arguments: &Value, key: &str, default: f64) -> Result<f64, String> {
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(value) => value
            .as_f64()
            .map(|number| number.clamp(0.0, 1.0))
            .ok_or_else(|| format!("参数 {key} 必须是 0-1 的数字。")),
    }
}

fn tools_list() -> Value {
    json!({
        "tools": [
            {
                "name": "memory_search",
                "description": "搜索用户的长期记忆（宿主 You AI 加密存储）。当需要个性化回答、回忆用户偏好/习惯/关系/重要事件时主动调用。返回符合治理阈值的事实列表。",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "检索关键词，用用户关注的事物描述" },
                        "limit": { "type": "integer", "description": "最多返回条数，默认 6，上限 10" }
                    },
                    "required": ["query"]
                }
            },
            {
                "name": "memory_save",
                "description": "把用户明确陈述或强烈暗示的持久事实（稳定偏好、习惯、关系、重要事件）写入用户的长期记忆（宿主加密存储，可纠正可删除）。不要保存密码、地址、电话、财务信息等敏感数据；不要保存一次性临时信息。",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "memory_type": { "type": "string", "enum": ["semantic", "episodic", "procedural", "relationship"], "description": "semantic=持久事实与偏好；episodic=重要经历；procedural=习惯流程；relationship=人物关系" },
                        "subject": { "type": "string", "description": "简短主题标签，如『饮食偏好』" },
                        "content": { "type": "string", "description": "事实内容一句话" },
                        "confidence": { "type": "number", "description": "0-1，用户明确陈述用 0.9 以上" },
                        "importance": { "type": "number", "description": "0-1，越影响未来互动越高" },
                        "sensitivity": { "type": "string", "enum": ["normal", "sensitive", "restricted"], "description": "默认 normal；敏感信息不应保存" }
                    },
                    "required": ["memory_type", "subject", "content"]
                }
            },
            {
                "name": "memory_delete",
                "description": "用户明确要求忘记/删除某条长期记忆时调用。删除前必须先用 memory_search 找到目标并把内容原文给用户确认；本工具只在查询命中唯一一条记忆时执行彻底删除，命中多条会返回候选要求缩小范围。无法删除敏感度为 sensitive/restricted 的记忆（只能在桌宠设置页操作）。",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "描述要删除的记忆内容，越具体越好" }
                    },
                    "required": ["query"]
                }
            }
        ]
    })
}

fn tool_result(text: String, is_error: bool) -> Value {
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": is_error,
    })
}

fn handle_request(storage: &mut Option<Arc<Storage>>, request: &Value) -> Option<Value> {
    let id = request.get("id").cloned();
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    match method {
        "initialize" => {
            let requested = request
                .pointer("/params/protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2024-11-05");
            id.map(|id| {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "protocolVersion": requested,
                        "capabilities": { "tools": { "listChanged": false } },
                        "serverInfo": { "name": SERVER_NAME, "version": SERVER_VERSION },
                    }
                })
            })
        }
        "notifications/initialized" | "notifications/cancelled" => None,
        "ping" => id.map(|id| json!({ "jsonrpc": "2.0", "id": id, "result": {} })),
        "tools/list" => id.map(|id| json!({ "jsonrpc": "2.0", "id": id, "result": tools_list() })),
        "tools/call" => {
            let id = id?;
            let name = request
                .pointer("/params/name")
                .and_then(Value::as_str)
                .unwrap_or("");
            let empty = Value::Object(Default::default());
            let arguments = request
                .pointer("/params/arguments")
                .unwrap_or(&empty);
            let result = (|| {
                if storage.is_none() {
                    let data_dir = you_ai_lib::storage::default_data_dir()?;
                    let opened = Storage::open_in_dir(&data_dir).map(Arc::new);
                    *storage = Some(opened?);
                }
                let storage = storage.as_ref().expect("storage initialized");
                match name {
                    "memory_search" => tool_memory_search(storage, arguments),
                    "memory_save" => {
                        let storage = Arc::clone(storage);
                        tool_memory_save(&storage, arguments)
                    }
                    "memory_delete" => tool_memory_delete(storage, arguments),
                    _ => Err(format!("未知工具 {name}。")),
                }
            })();
            let (text, is_error) = match result {
                Ok(text) => (text, false),
                Err(error) => (error, true),
            };
            Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": tool_result(text, is_error),
            }))
        }
        _ => id.map(|id| {
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("method not found: {method}") },
            })
        }),
    }
}

fn main() {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut storage: Option<Arc<Storage>> = None;
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let request: Value = match serde_json::from_str(line) {
            Ok(request) => request,
            Err(error) => {
                eprintln!("you-ai-memory-mcp: 无法解析输入行：{error}");
                continue;
            }
        };
        if let Some(response) = handle_request(&mut storage, &request) {
            let mut out = stdout.lock();
            let _ = writeln!(out, "{}", response);
            let _ = out.flush();
        }
    }
}
