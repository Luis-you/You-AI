use rusqlite::{params, Connection, OptionalExtension, Transaction};

use super::{new_record_id, Storage};

const MAX_CONTENT_CHARS: usize = 8_000;
const MAX_SUBJECT_CHARS: usize = 256;
const MAX_SOURCE_EVENT_ID_CHARS: usize = 128;
const MAX_CHANGE_REASON_CHARS: usize = 512;
const MAX_AUDIT_REASON_CODE_CHARS: usize = 64;
const MAX_LIST_LIMIT: usize = 200;
const MEMORY_TYPES: &[&str] = &["episodic", "semantic", "procedural", "relationship"];
const SENSITIVITIES: &[&str] = &["normal", "sensitive", "restricted"];
const CANDIDATE_DECISIONS: &[&str] = &[
    "accepted",
    "rejected_sensitive",
    "rejected_policy",
    "rejected_duplicate",
    "rejected_invalid",
    "failed",
];
const CANDIDATE_EXTRACTORS: &[&str] = &["local_rule", "mimo"];

#[derive(Debug, Clone)]
pub(crate) struct NewMemory<'a> {
    pub(crate) memory_type: &'a str,
    pub(crate) content: &'a str,
    pub(crate) subject: &'a str,
    pub(crate) source_event_id: Option<&'a str>,
    pub(crate) confidence: f64,
    pub(crate) importance: f64,
    pub(crate) sensitivity: &'a str,
    pub(crate) valid_from: Option<&'a str>,
    pub(crate) valid_to: Option<&'a str>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub(crate) struct MemoryRecord {
    pub(crate) id: String,
    pub(crate) memory_type: String,
    pub(crate) content: String,
    pub(crate) subject: String,
    pub(crate) source_event_id: Option<String>,
    pub(crate) confidence: f64,
    pub(crate) importance: f64,
    pub(crate) sensitivity: String,
    pub(crate) valid_from: String,
    pub(crate) valid_to: Option<String>,
    pub(crate) supersedes_id: Option<String>,
    pub(crate) last_recalled_at: Option<String>,
    pub(crate) status: String,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
    pub(crate) deleted_at: Option<String>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub(crate) struct MemoryVersionRecord {
    pub(crate) id: String,
    pub(crate) memory_id: String,
    pub(crate) version: i64,
    pub(crate) operation: String,
    pub(crate) memory_type: String,
    pub(crate) content: String,
    pub(crate) subject: String,
    pub(crate) source_event_id: Option<String>,
    pub(crate) confidence: f64,
    pub(crate) importance: f64,
    pub(crate) sensitivity: String,
    pub(crate) valid_from: String,
    pub(crate) valid_to: Option<String>,
    pub(crate) supersedes_id: Option<String>,
    pub(crate) status: String,
    pub(crate) change_reason: Option<String>,
    pub(crate) recorded_at: String,
}

#[derive(Debug, Clone)]
pub(crate) struct MemoryCandidateAudit<'a> {
    pub(crate) conversation_id: &'a str,
    pub(crate) source_user_message_id: &'a str,
    pub(crate) source_assistant_message_id: &'a str,
    pub(crate) decision: &'a str,
    pub(crate) reason_code: &'a str,
    pub(crate) extractor: &'a str,
}

impl Storage {
    pub(crate) fn create_memory(&self, memory: NewMemory<'_>) -> Result<MemoryRecord, String> {
        validate_memory(&memory)?;
        let memory_id = new_record_id()?;
        let version_id = new_record_id()?;
        let mut connection = self.connection();
        validate_memory_times(&connection, &memory)?;
        let transaction = connection
            .transaction()
            .map_err(|error| format!("无法开启记忆事务：{error}"))?;

        insert_memory(&transaction, &memory_id, &memory, None)?;
        append_memory_version(&transaction, &version_id, &memory_id, "created", None)?;
        let saved = read_memory(&transaction, &memory_id)?
            .ok_or_else(|| "记忆创建后立即读取失败。".to_string())?;
        transaction
            .commit()
            .map_err(|error| format!("无法提交记忆事务：{error}"))?;
        Ok(saved)
    }

    pub(crate) fn has_active_memory_duplicate(
        &self,
        memory: &NewMemory<'_>,
    ) -> Result<bool, String> {
        validate_memory(memory)?;
        let canonical_key = canonical_memory_key(memory);
        let connection = self.connection();
        has_active_memory_duplicate(&connection, &canonical_key)
    }

    pub(crate) fn record_memory_candidate_audit(
        &self,
        audit: MemoryCandidateAudit<'_>,
    ) -> Result<(), String> {
        validate_candidate_audit(&audit, None)?;
        let audit_id = new_record_id()?;
        let mut connection = self.connection();
        let transaction = connection
            .transaction()
            .map_err(|error| format!("无法开启记忆候选审计事务：{error}"))?;
        insert_memory_candidate_audit(&transaction, &audit_id, &audit, None)?;
        transaction
            .commit()
            .map_err(|error| format!("无法提交记忆候选审计事务：{error}"))
    }

    pub(crate) fn create_memory_with_candidate_audit(
        &self,
        memory: NewMemory<'_>,
        audit: MemoryCandidateAudit<'_>,
    ) -> Result<MemoryRecord, String> {
        validate_memory(&memory)?;
        validate_candidate_audit(&audit, Some("memory"))?;
        let memory_id = new_record_id()?;
        let version_id = new_record_id()?;
        let audit_id = new_record_id()?;
        let mut connection = self.connection();
        validate_memory_times(&connection, &memory)?;
        let transaction = connection
            .transaction()
            .map_err(|error| format!("无法开启记忆候选写入事务：{error}"))?;

        let canonical_key = canonical_memory_key(&memory);
        if has_active_memory_duplicate(&transaction, &canonical_key)? {
            return Err("候选记忆与当前有效记忆重复。".to_string());
        }

        insert_memory(&transaction, &memory_id, &memory, None)?;
        append_memory_version(&transaction, &version_id, &memory_id, "created", None)?;
        insert_memory_candidate_audit(&transaction, &audit_id, &audit, Some(&memory_id))?;
        let saved = read_memory(&transaction, &memory_id)?
            .ok_or_else(|| "候选记忆创建后立即读取失败。".to_string())?;
        transaction
            .commit()
            .map_err(|error| format!("无法提交记忆候选写入事务：{error}"))?;
        Ok(saved)
    }

    pub(crate) fn get_memory(&self, id: &str) -> Result<Option<MemoryRecord>, String> {
        validate_record_id(id)?;
        read_memory(&self.connection(), id)
    }

    pub(crate) fn list_active_memories(&self, limit: usize) -> Result<Vec<MemoryRecord>, String> {
        if !(1..=MAX_LIST_LIMIT).contains(&limit) {
            return Err(format!("记忆查询数量必须在 1 到 {MAX_LIST_LIMIT} 之间。"));
        }
        let connection = self.connection();
        let mut statement = connection
            .prepare(
                "SELECT id, type, content, subject, source_event_id, confidence, importance,
                        sensitivity, valid_from, valid_to, supersedes_id, last_recalled_at,
                        status, created_at, updated_at, deleted_at
                 FROM memory_items
                 WHERE status = 'active'
                 ORDER BY importance DESC, valid_from DESC, id
                 LIMIT ?1",
            )
            .map_err(|error| format!("无法查询有效记忆：{error}"))?;
        let rows = statement
            .query_map(params![limit as i64], map_memory)
            .map_err(|error| format!("无法读取有效记忆：{error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("记忆记录解析失败：{error}"))
    }

    pub(crate) fn supersede_memory(
        &self,
        existing_id: &str,
        replacement: NewMemory<'_>,
        reason: &str,
    ) -> Result<MemoryRecord, String> {
        validate_record_id(existing_id)?;
        validate_memory(&replacement)?;
        validate_change_reason(reason)?;

        let replacement_id = new_record_id()?;
        let old_version_id = new_record_id()?;
        let new_version_id = new_record_id()?;
        let mut connection = self.connection();
        let transaction = connection
            .transaction()
            .map_err(|error| format!("无法开启记忆纠正事务：{error}"))?;

        let existing = read_memory(&transaction, existing_id)?
            .ok_or_else(|| "待纠正的记忆不存在。".to_string())?;
        if existing.status != "active" {
            return Err("只有有效记忆可以被纠正。".to_string());
        }

        let replacement = NewMemory {
            memory_type: replacement.memory_type,
            content: replacement.content,
            subject: replacement.subject,
            source_event_id: replacement.source_event_id,
            confidence: replacement.confidence,
            importance: replacement.importance,
            sensitivity: replacement.sensitivity,
            valid_from: Some(replacement.valid_from.unwrap_or(&existing.valid_from)),
            valid_to: replacement.valid_to,
        };
        validate_memory_times(&transaction, &replacement)?;
        let replacement_valid_from = replacement
            .valid_from
            .expect("replacement valid_from is always resolved");
        let replacement_precedes_existing = transaction
            .query_row(
                "SELECT julianday(?1) < julianday(?2)",
                params![replacement_valid_from, existing.valid_from],
                |row| row.get::<_, bool>(0),
            )
            .map_err(|error| format!("无法校验替代记忆时间：{error}"))?;
        if replacement_precedes_existing {
            return Err("替代记忆的生效时间不能早于原记忆。".to_string());
        }

        let updated = transaction
            .execute(
                "UPDATE memory_items
                 SET status = 'superseded',
                     valid_to = CASE
                         WHEN valid_to IS NULL OR julianday(valid_to) > julianday(?2) THEN ?2
                         ELSE valid_to
                     END,
                     updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                 WHERE id = ?1 AND status = 'active'",
                params![existing_id, replacement_valid_from],
            )
            .map_err(|error| format!("无法标记原记忆为已替代：{error}"))?;
        if updated != 1 {
            return Err("原记忆状态已变化，无法完成纠正。".to_string());
        }

        append_memory_version(
            &transaction,
            &old_version_id,
            existing_id,
            "superseded",
            Some(reason),
        )?;
        insert_memory(
            &transaction,
            &replacement_id,
            &replacement,
            Some(existing_id),
        )?;
        let replacement_record = read_memory(&transaction, &replacement_id)?
            .ok_or_else(|| "替代记忆创建后立即读取失败。".to_string())?;
        append_memory_version(
            &transaction,
            &new_version_id,
            &replacement_id,
            "created",
            Some(reason),
        )?;
        transaction
            .commit()
            .map_err(|error| format!("无法提交记忆纠正事务：{error}"))?;
        Ok(replacement_record)
    }

    pub(crate) fn soft_delete_memory(&self, id: &str, reason: &str) -> Result<(), String> {
        validate_record_id(id)?;
        validate_change_reason(reason)?;
        let version_id = new_record_id()?;
        let mut connection = self.connection();
        let transaction = connection
            .transaction()
            .map_err(|error| format!("无法开启记忆删除事务：{error}"))?;

        let updated = transaction
            .execute(
                "UPDATE memory_items
                 SET status = 'deleted',
                     valid_to = COALESCE(
                         valid_to,
                         CASE
                             WHEN julianday(valid_from) > julianday(strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
                                 THEN valid_from
                             ELSE strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                         END
                     ),
                     deleted_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
                     updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                 WHERE id = ?1 AND status = 'active'",
                params![id],
            )
            .map_err(|error| format!("无法软删除记忆：{error}"))?;
        if updated != 1 {
            return Err("记忆不存在或已经不是有效状态。".to_string());
        }
        append_memory_version(&transaction, &version_id, id, "deleted", Some(reason))?;
        transaction
            .commit()
            .map_err(|error| format!("无法提交记忆删除事务：{error}"))
    }

    pub(crate) fn list_memory_versions(
        &self,
        memory_id: &str,
    ) -> Result<Vec<MemoryVersionRecord>, String> {
        validate_record_id(memory_id)?;
        let connection = self.connection();
        let mut statement = connection
            .prepare(
                "SELECT id, memory_id, version, operation, type, content, subject,
                        source_event_id, confidence, importance, sensitivity, valid_from,
                        valid_to, supersedes_id, status, change_reason, recorded_at
                 FROM memory_versions WHERE memory_id = ?1 ORDER BY version",
            )
            .map_err(|error| format!("无法查询记忆修订记录：{error}"))?;
        let rows = statement
            .query_map(params![memory_id], |row| {
                Ok(MemoryVersionRecord {
                    id: row.get(0)?,
                    memory_id: row.get(1)?,
                    version: row.get(2)?,
                    operation: row.get(3)?,
                    memory_type: row.get(4)?,
                    content: row.get(5)?,
                    subject: row.get(6)?,
                    source_event_id: row.get(7)?,
                    confidence: row.get(8)?,
                    importance: row.get(9)?,
                    sensitivity: row.get(10)?,
                    valid_from: row.get(11)?,
                    valid_to: row.get(12)?,
                    supersedes_id: row.get(13)?,
                    status: row.get(14)?,
                    change_reason: row.get(15)?,
                    recorded_at: row.get(16)?,
                })
            })
            .map_err(|error| format!("无法读取记忆修订记录：{error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("记忆修订记录解析失败：{error}"))
    }
}

fn insert_memory(
    transaction: &Transaction<'_>,
    id: &str,
    memory: &NewMemory<'_>,
    supersedes_id: Option<&str>,
) -> Result<(), String> {
    let canonical_key = canonical_memory_key(memory);
    transaction
        .execute(
            "INSERT INTO memory_items (
                id, type, content, subject, source_event_id, confidence, importance,
                sensitivity, valid_from, valid_to, supersedes_id, canonical_key
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                COALESCE(?9, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')), ?10, ?11, ?12
             )",
            params![
                id,
                memory.memory_type,
                memory.content,
                memory.subject,
                memory.source_event_id,
                memory.confidence,
                memory.importance,
                memory.sensitivity,
                memory.valid_from,
                memory.valid_to,
                supersedes_id,
                canonical_key,
            ],
        )
        .map_err(|error| format!("无法写入记忆：{error}"))?;
    Ok(())
}

fn insert_memory_candidate_audit(
    transaction: &Transaction<'_>,
    audit_id: &str,
    audit: &MemoryCandidateAudit<'_>,
    memory_id: Option<&str>,
) -> Result<(), String> {
    transaction
        .execute(
            "INSERT INTO memory_candidate_audits (
                id, conversation_id, source_user_message_id, source_assistant_message_id,
                memory_id, decision, reason_code, extractor
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                audit_id,
                audit.conversation_id,
                audit.source_user_message_id,
                audit.source_assistant_message_id,
                memory_id,
                audit.decision,
                audit.reason_code,
                audit.extractor,
            ],
        )
        .map_err(|error| format!("无法写入记忆候选审计：{error}"))?;
    Ok(())
}

fn append_memory_version(
    transaction: &Transaction<'_>,
    version_id: &str,
    memory_id: &str,
    operation: &str,
    change_reason: Option<&str>,
) -> Result<(), String> {
    let inserted = transaction
        .execute(
            "INSERT INTO memory_versions (
                id, memory_id, version, operation, type, content, subject, source_event_id,
                confidence, importance, sensitivity, valid_from, valid_to, supersedes_id,
                status, change_reason
             )
             SELECT ?2, item.id,
                    COALESCE((SELECT MAX(version) + 1 FROM memory_versions WHERE memory_id = item.id), 1),
                    ?3, item.type, item.content, item.subject, item.source_event_id,
                    item.confidence, item.importance, item.sensitivity, item.valid_from,
                    item.valid_to, item.supersedes_id, item.status, ?4
             FROM memory_items AS item WHERE item.id = ?1",
            params![memory_id, version_id, operation, change_reason],
        )
        .map_err(|error| format!("无法追加记忆修订记录：{error}"))?;
    if inserted != 1 {
        return Err("待记录修订的记忆不存在。".to_string());
    }
    Ok(())
}

fn read_memory(connection: &Connection, id: &str) -> Result<Option<MemoryRecord>, String> {
    connection
        .query_row(
            "SELECT id, type, content, subject, source_event_id, confidence, importance,
                    sensitivity, valid_from, valid_to, supersedes_id, last_recalled_at,
                    status, created_at, updated_at, deleted_at
             FROM memory_items WHERE id = ?1",
            params![id],
            map_memory,
        )
        .optional()
        .map_err(|error| format!("无法读取记忆：{error}"))
}

fn map_memory(row: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryRecord> {
    Ok(MemoryRecord {
        id: row.get(0)?,
        memory_type: row.get(1)?,
        content: row.get(2)?,
        subject: row.get(3)?,
        source_event_id: row.get(4)?,
        confidence: row.get(5)?,
        importance: row.get(6)?,
        sensitivity: row.get(7)?,
        valid_from: row.get(8)?,
        valid_to: row.get(9)?,
        supersedes_id: row.get(10)?,
        last_recalled_at: row.get(11)?,
        status: row.get(12)?,
        created_at: row.get(13)?,
        updated_at: row.get(14)?,
        deleted_at: row.get(15)?,
    })
}

fn validate_memory(memory: &NewMemory<'_>) -> Result<(), String> {
    validate_enum("记忆类型", memory.memory_type, MEMORY_TYPES)?;
    validate_required("记忆内容", memory.content, MAX_CONTENT_CHARS)?;
    validate_required("记忆主题", memory.subject, MAX_SUBJECT_CHARS)?;
    if let Some(source_event_id) = memory.source_event_id {
        validate_required("来源事件 ID", source_event_id, MAX_SOURCE_EVENT_ID_CHARS)?;
    }
    validate_score("置信度", memory.confidence)?;
    validate_score("重要度", memory.importance)?;
    validate_enum("敏感度", memory.sensitivity, SENSITIVITIES)
}

fn validate_candidate_audit(
    audit: &MemoryCandidateAudit<'_>,
    expected_memory_id: Option<&str>,
) -> Result<(), String> {
    validate_required("会话 ID", audit.conversation_id, 64)?;
    validate_required("用户消息 ID", audit.source_user_message_id, 64)?;
    validate_required("助手消息 ID", audit.source_assistant_message_id, 64)?;
    validate_enum("候选决策", audit.decision, CANDIDATE_DECISIONS)?;
    validate_required(
        "候选原因代码",
        audit.reason_code,
        MAX_AUDIT_REASON_CODE_CHARS,
    )?;
    if !audit
        .reason_code
        .chars()
        .all(|character| character.is_ascii_lowercase() || character == '_')
    {
        return Err("候选原因代码只能使用小写英文和下划线。".to_string());
    }
    validate_enum("候选提取器", audit.extractor, CANDIDATE_EXTRACTORS)?;

    match (audit.decision, expected_memory_id.is_some()) {
        ("accepted", true) => Ok(()),
        ("accepted", false) => Err("接受的候选必须关联记忆记录。".to_string()),
        (_, false) => Ok(()),
        _ => Err("被拒绝或失败的候选不能关联记忆记录。".to_string()),
    }
}

fn validate_memory_times(connection: &Connection, memory: &NewMemory<'_>) -> Result<(), String> {
    if let Some(valid_from) = memory.valid_from {
        validate_timestamp(connection, "生效时间", valid_from)?;
    }
    if let Some(valid_to) = memory.valid_to {
        validate_timestamp(connection, "失效时间", valid_to)?;
    }
    if let (Some(valid_from), Some(valid_to)) = (memory.valid_from, memory.valid_to) {
        let ordered = connection
            .query_row(
                "SELECT julianday(?2) >= julianday(?1)",
                params![valid_from, valid_to],
                |row| row.get::<_, bool>(0),
            )
            .map_err(|error| format!("无法校验记忆有效期：{error}"))?;
        if !ordered {
            return Err("失效时间不能早于生效时间。".to_string());
        }
    }
    Ok(())
}

fn validate_timestamp(connection: &Connection, label: &str, value: &str) -> Result<(), String> {
    if value.chars().count() > 64 {
        return Err(format!("{label}长度不能超过 64 个字符。"));
    }
    let valid = connection
        .query_row("SELECT julianday(?1) IS NOT NULL", params![value], |row| {
            row.get::<_, bool>(0)
        })
        .map_err(|error| format!("无法校验{label}：{error}"))?;
    if !valid {
        return Err(format!("{label}不是有效时间。"));
    }
    Ok(())
}

fn validate_record_id(id: &str) -> Result<(), String> {
    validate_required("记忆 ID", id, 64)
}

fn validate_change_reason(reason: &str) -> Result<(), String> {
    validate_required("变更原因", reason, MAX_CHANGE_REASON_CHARS)
}

fn validate_required(label: &str, value: &str, max_chars: usize) -> Result<(), String> {
    let length = value.chars().count();
    if value.trim().is_empty() {
        return Err(format!("{label}不能为空。"));
    }
    if length > max_chars {
        return Err(format!("{label}长度不能超过 {max_chars} 个字符。"));
    }
    Ok(())
}

fn validate_enum(label: &str, value: &str, allowed: &[&str]) -> Result<(), String> {
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(format!("{label}取值无效。"))
    }
}

fn validate_score(label: &str, value: f64) -> Result<(), String> {
    if value.is_finite() && (0.0..=1.0).contains(&value) {
        Ok(())
    } else {
        Err(format!("{label}必须是 0 到 1 之间的有限数值。"))
    }
}

fn canonical_memory_key(memory: &NewMemory<'_>) -> String {
    canonical_memory_key_from_parts(memory.memory_type, memory.subject, memory.content)
}

fn canonical_memory_key_from_parts(memory_type: &str, subject: &str, content: &str) -> String {
    format!(
        "{}\u{001f}{}\u{001f}{}",
        normalize_memory_key_part(memory_type),
        normalize_memory_key_part(subject),
        normalize_memory_key_part(content),
    )
}

fn has_active_memory_duplicate(
    connection: &Connection,
    canonical_key: &str,
) -> Result<bool, String> {
    let indexed_duplicate: bool = connection
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM memory_items
                WHERE status = 'active' AND canonical_key = ?1
             )",
            params![canonical_key],
            |row| row.get(0),
        )
        .map_err(|error| format!("无法检查重复记忆：{error}"))?;
    if indexed_duplicate {
        return Ok(true);
    }

    let mut statement = connection
        .prepare(
            "SELECT type, subject, content
             FROM memory_items
             WHERE status = 'active' AND canonical_key IS NULL",
        )
        .map_err(|error| format!("无法检查重复记忆：{error}"))?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|error| format!("无法检查重复记忆：{error}"))?;
    for row in rows {
        let (memory_type, subject, content) =
            row.map_err(|error| format!("无法读取重复记忆：{error}"))?;
        let stored_key = canonical_memory_key_from_parts(&memory_type, &subject, &content);
        if stored_key == canonical_key {
            return Ok(true);
        }
    }
    Ok(false)
}

fn normalize_memory_key_part(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .flat_map(char::to_lowercase)
        .collect()
}
