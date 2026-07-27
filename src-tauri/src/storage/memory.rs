use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::Serialize;
use std::{collections::HashSet, sync::Mutex};

use crate::embeddings::{
    embed_texts, memory_embedding_text, valid_embedding, BGE_M3_MODEL_ID, EMBEDDING_DIMENSION,
    MAX_EMBEDDING_BATCH_SIZE,
};

use super::{new_record_id, Storage};

const MAX_CONTENT_CHARS: usize = 8_000;
const MAX_SUBJECT_CHARS: usize = 256;
const MAX_SOURCE_EVENT_ID_CHARS: usize = 128;
const MAX_CHANGE_REASON_CHARS: usize = 512;
const MAX_AUDIT_REASON_CODE_CHARS: usize = 64;
const MAX_LIST_LIMIT: usize = 200;
const MAX_SEARCH_QUERY_CHARS: usize = 256;
const MAX_EMBEDDING_MODEL_ID_CHARS: usize = 128;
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
const CANDIDATE_EXTRACTORS: &[&str] = &["local_rule", "mimo", "openai_compatible"];
static MEMORY_EMBEDDING_INDEX_LOCK: Mutex<()> = Mutex::new(());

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
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MemoryDeletionReceipt {
    pub(crate) deleted_item_count: usize,
    pub(crate) deleted_version_count: usize,
    pub(crate) deleted_candidate_audit_count: usize,
    pub(crate) deleted_search_index_count: usize,
    pub(crate) deleted_vector_count: usize,
    pub(crate) cleanup_warning: Option<String>,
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

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MemoryCandidateAuditSummary {
    pub(crate) decision: String,
    pub(crate) reason_code: String,
    pub(crate) extractor: String,
    pub(crate) created_at: String,
}

#[derive(Debug, Clone)]
pub(crate) struct PendingMemoryEmbedding {
    pub(crate) memory_id: String,
    pub(crate) subject: String,
    pub(crate) content: String,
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
        upsert_memory_search_index(&transaction, &memory_id)?;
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
        upsert_memory_search_index(&transaction, &memory_id)?;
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

    pub(crate) fn latest_memory_candidate_audit(
        &self,
    ) -> Result<Option<MemoryCandidateAuditSummary>, String> {
        self.connection()
            .query_row(
                "SELECT decision, reason_code, extractor, created_at
                 FROM memory_candidate_audits
                 ORDER BY created_at DESC, rowid DESC
                 LIMIT 1",
                [],
                |row| {
                    Ok(MemoryCandidateAuditSummary {
                        decision: row.get(0)?,
                        reason_code: row.get(1)?,
                        extractor: row.get(2)?,
                        created_at: row.get(3)?,
                    })
                },
            )
            .optional()
            .map_err(|error| format!("无法读取最近记忆提炼状态：{error}"))
    }

    pub(crate) fn search_active_memories(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<MemoryRecord>, String> {
        if !(1..=MAX_LIST_LIMIT).contains(&limit) {
            return Err(format!("记忆查询数量必须在 1 到 {MAX_LIST_LIMIT} 之间。"));
        }
        let match_expression = build_search_match_expression(query)?;
        let connection = self.connection();
        let mut statement = connection
            .prepare(
                "SELECT item.id, item.type, item.content, item.subject, item.source_event_id,
                        item.confidence, item.importance, item.sensitivity, item.valid_from,
                        item.valid_to, item.supersedes_id, item.last_recalled_at, item.status,
                        item.created_at, item.updated_at, item.deleted_at
                 FROM memory_fts
                 JOIN memory_items AS item ON item.id = memory_fts.memory_id
                 WHERE memory_fts MATCH ?1 AND item.status = 'active'
                 ORDER BY bm25(memory_fts), item.importance DESC, item.valid_from DESC, item.id
                 LIMIT ?2",
            )
            .map_err(|error| format!("无法准备记忆关键词检索：{error}"))?;
        let rows = statement
            .query_map(params![match_expression, limit as i64], map_memory)
            .map_err(|error| format!("无法执行记忆关键词检索：{error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("记忆关键词检索记录解析失败：{error}"))
    }

    pub(crate) fn list_pending_memory_embeddings(
        &self,
        model_id: &str,
        limit: usize,
    ) -> Result<Vec<PendingMemoryEmbedding>, String> {
        validate_embedding_model_id(model_id)?;
        if !(1..=MAX_LIST_LIMIT).contains(&limit) {
            return Err(format!("记忆查询数量必须在 1 到 {MAX_LIST_LIMIT} 之间。"));
        }
        let connection = self.connection();
        let mut statement = connection
            .prepare(
                "SELECT item.id, item.subject, item.content
                 FROM memory_items AS item
                 LEFT JOIN memory_embeddings AS embedding ON embedding.memory_id = item.id
                 WHERE item.status = 'active'
                   AND (
                       embedding.memory_id IS NULL
                       OR embedding.model_id <> ?1
                       OR embedding.source_updated_at <> item.updated_at
                   )
                 ORDER BY item.importance DESC, item.valid_from DESC, item.id
                 LIMIT ?2",
            )
            .map_err(|error| format!("无法准备待嵌入记忆查询：{error}"))?;
        let rows = statement
            .query_map(params![model_id, limit as i64], |row| {
                Ok(PendingMemoryEmbedding {
                    memory_id: row.get(0)?,
                    subject: row.get(1)?,
                    content: row.get(2)?,
                })
            })
            .map_err(|error| format!("无法读取待嵌入记忆：{error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("待嵌入记忆记录解析失败：{error}"))
    }

    pub(crate) fn replace_memory_embedding(
        &self,
        memory_id: &str,
        model_id: &str,
        embedding: &[f32],
    ) -> Result<(), String> {
        validate_record_id(memory_id)?;
        validate_embedding_model_id(model_id)?;
        if !valid_embedding(embedding) {
            return Err(format!(
                "嵌入向量必须包含 {EMBEDDING_DIMENSION} 个有限数值。"
            ));
        }
        let embedding_json = serde_json::to_string(embedding)
            .map_err(|error| format!("无法序列化嵌入向量：{error}"))?;
        let mut connection = self.connection();
        let transaction = connection
            .transaction()
            .map_err(|error| format!("无法开启记忆向量写入事务：{error}"))?;
        let source_updated_at = transaction
            .query_row(
                "SELECT updated_at FROM memory_items WHERE id = ?1 AND status = 'active'",
                params![memory_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|error| format!("无法读取待嵌入记忆：{error}"))?
            .ok_or_else(|| "待嵌入记忆不存在或不是有效状态。".to_string())?;
        remove_memory_vector_index(&transaction, memory_id)?;
        transaction
            .execute(
                "INSERT INTO memory_vec (embedding, memory_id) VALUES (?1, ?2)",
                params![embedding_json, memory_id],
            )
            .map_err(|error| format!("无法写入记忆向量索引：{error}"))?;
        let vector_rowid = transaction.last_insert_rowid();
        transaction
            .execute(
                "INSERT INTO memory_embeddings (
                    memory_id, model_id, source_updated_at, vector_rowid
                 ) VALUES (?1, ?2, ?3, ?4)",
                params![memory_id, model_id, source_updated_at, vector_rowid],
            )
            .map_err(|error| format!("无法写入记忆向量元数据：{error}"))?;
        transaction
            .commit()
            .map_err(|error| format!("无法提交记忆向量写入事务：{error}"))
    }

    pub(crate) fn rebuild_memory_vector_index(&self) -> Result<(), String> {
        let mut connection = self.connection();
        let transaction = connection
            .transaction()
            .map_err(|error| format!("无法开启记忆向量重建事务：{error}"))?;
        transaction
            .execute("DELETE FROM memory_embeddings", [])
            .map_err(|error| format!("无法清空记忆向量元数据：{error}"))?;
        transaction
            .execute("DELETE FROM memory_vec", [])
            .map_err(|error| format!("无法清空记忆向量索引：{error}"))?;
        transaction
            .commit()
            .map_err(|error| format!("无法提交记忆向量重建事务：{error}"))
    }

    /// 为已提交的活跃事实补齐 BGE-M3 向量；调用方应在后台任务中执行。
    pub(crate) fn index_pending_memory_embeddings(&self, limit: usize) -> Result<usize, String> {
        let _index_guard = MEMORY_EMBEDDING_INDEX_LOCK
            .lock()
            .map_err(|_| "记忆向量索引任务状态异常。".to_string())?;
        let pending = self.list_pending_memory_embeddings(BGE_M3_MODEL_ID, limit)?;
        let mut indexed = 0;
        for batch in pending.chunks(MAX_EMBEDDING_BATCH_SIZE) {
            let texts = batch
                .iter()
                .map(|memory| memory_embedding_text(&memory.subject, &memory.content))
                .collect::<Vec<_>>();
            let embeddings = embed_texts(&texts)?;
            for (memory, embedding) in batch.iter().zip(embeddings) {
                self.replace_memory_embedding(&memory.memory_id, BGE_M3_MODEL_ID, &embedding)?;
                indexed += 1;
            }
        }
        Ok(indexed)
    }

    pub(crate) fn search_active_memories_by_vector(
        &self,
        model_id: &str,
        embedding: &[f32],
        limit: usize,
    ) -> Result<Vec<MemoryRecord>, String> {
        validate_embedding_model_id(model_id)?;
        if !valid_embedding(embedding) {
            return Err(format!(
                "嵌入向量必须包含 {EMBEDDING_DIMENSION} 个有限数值。"
            ));
        }
        if !(1..=MAX_LIST_LIMIT).contains(&limit) {
            return Err(format!("记忆查询数量必须在 1 到 {MAX_LIST_LIMIT} 之间。"));
        }
        let embedding_json = serde_json::to_string(embedding)
            .map_err(|error| format!("无法序列化检索向量：{error}"))?;
        let connection = self.connection();
        let mut statement = connection
            .prepare(
                "SELECT item.id, item.type, item.content, item.subject, item.source_event_id,
                        item.confidence, item.importance, item.sensitivity, item.valid_from,
                        item.valid_to, item.supersedes_id, item.last_recalled_at, item.status,
                        item.created_at, item.updated_at, item.deleted_at
                 FROM memory_vec
                 JOIN memory_embeddings AS embedding_metadata
                     ON embedding_metadata.vector_rowid = memory_vec.rowid
                 JOIN memory_items AS item ON item.id = embedding_metadata.memory_id
                 WHERE memory_vec.embedding MATCH ?1
                   AND memory_vec.k = ?2
                   AND embedding_metadata.model_id = ?3
                   AND embedding_metadata.source_updated_at = item.updated_at
                   AND item.status = 'active'
                 ORDER BY memory_vec.distance, item.importance DESC, item.valid_from DESC, item.id",
            )
            .map_err(|error| format!("无法准备记忆向量检索：{error}"))?;
        let rows = statement
            .query_map(params![embedding_json, limit as i64, model_id], map_memory)
            .map_err(|error| format!("无法执行记忆向量检索：{error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("记忆向量检索记录解析失败：{error}"))
    }

    pub(crate) fn has_active_memory_embeddings(&self, model_id: &str) -> Result<bool, String> {
        validate_embedding_model_id(model_id)?;
        self.connection()
            .query_row(
                "SELECT EXISTS(
                    SELECT 1
                    FROM memory_embeddings AS embedding
                    JOIN memory_items AS item ON item.id = embedding.memory_id
                    WHERE embedding.model_id = ?1
                      AND embedding.source_updated_at = item.updated_at
                      AND item.status = 'active'
                      AND julianday(item.valid_from) <= julianday('now')
                      AND (item.valid_to IS NULL OR julianday(item.valid_to) >= julianday('now'))
                 )",
                params![model_id],
                |row| row.get(0),
            )
            .map_err(|error| format!("无法检查可用记忆向量：{error}"))
    }

    pub(crate) fn memory_is_effective_now(&self, id: &str) -> Result<bool, String> {
        validate_record_id(id)?;
        self.connection()
            .query_row(
                "SELECT EXISTS(
                    SELECT 1
                    FROM memory_items
                    WHERE id = ?1
                      AND status = 'active'
                      AND julianday(valid_from) <= julianday('now')
                      AND (valid_to IS NULL OR julianday(valid_to) >= julianday('now'))
                 )",
                params![id],
                |row| row.get(0),
            )
            .map_err(|error| format!("无法检查记忆有效期：{error}"))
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
        remove_memory_search_index(&transaction, existing_id)?;
        remove_memory_vector_index(&transaction, existing_id)?;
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
        upsert_memory_search_index(&transaction, &replacement_id)?;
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
        remove_memory_search_index(&transaction, id)?;
        remove_memory_vector_index(&transaction, id)?;
        transaction
            .commit()
            .map_err(|error| format!("无法提交记忆删除事务：{error}"))
    }

    /// 永久清除同一修订链的事实正文、修订正文和全部派生索引。
    /// 聊天消息不属于记忆存储，始终不在此操作范围内。
    pub(crate) fn hard_delete_memory_chain(
        &self,
        requested_id: &str,
    ) -> Result<MemoryDeletionReceipt, String> {
        validate_record_id(requested_id)?;

        let deletion_audit_id = new_record_id()?;
        let mut connection = self.connection();
        let transaction = connection
            .transaction()
            .map_err(|error| format!("无法开启记忆彻底删除事务：{error}"))?;
        let lineage_ids = memory_lineage_ids(&transaction, requested_id)?;

        let mut deleted_candidate_audit_count = 0;
        let mut deleted_search_index_count = 0;
        let mut deleted_vector_count = 0;
        let mut deleted_version_count = 0;

        for memory_id in &lineage_ids {
            deleted_candidate_audit_count += transaction
                .execute(
                    "DELETE FROM memory_candidate_audits WHERE memory_id = ?1",
                    params![memory_id],
                )
                .map_err(|error| format!("无法清除记忆候选审计：{error}"))?;
            deleted_search_index_count += transaction
                .execute(
                    "DELETE FROM memory_fts WHERE memory_id = ?1",
                    params![memory_id],
                )
                .map_err(|error| format!("无法清除记忆关键词索引：{error}"))?;
            deleted_vector_count += transaction
                .query_row(
                    "SELECT COUNT(*) FROM memory_embeddings WHERE memory_id = ?1",
                    params![memory_id],
                    |row| row.get::<_, i64>(0),
                )
                .map_err(|error| format!("无法统计记忆向量索引：{error}"))?
                as usize;
            remove_memory_vector_index(&transaction, memory_id)?;
            deleted_version_count += transaction
                .execute(
                    "DELETE FROM memory_versions WHERE memory_id = ?1",
                    params![memory_id],
                )
                .map_err(|error| format!("无法清除记忆修订记录：{error}"))?;
        }

        // 先解除链内自引用，确保 SQLite 不会因删除顺序触发 RESTRICT。
        for memory_id in &lineage_ids {
            transaction
                .execute(
                    "UPDATE memory_items SET supersedes_id = NULL WHERE id = ?1",
                    params![memory_id],
                )
                .map_err(|error| format!("无法解除记忆修订关联：{error}"))?;
        }

        let mut deleted_item_count = 0;
        for memory_id in &lineage_ids {
            deleted_item_count += transaction
                .execute("DELETE FROM memory_items WHERE id = ?1", params![memory_id])
                .map_err(|error| format!("无法清除记忆正文：{error}"))?;
        }
        if deleted_item_count != lineage_ids.len() {
            return Err("记忆彻底删除未能覆盖完整修订链。".to_string());
        }

        ensure_memory_chain_has_no_residue(&transaction, &lineage_ids)?;
        transaction
            .execute(
                "INSERT INTO memory_deletion_audits (
                    id, requested_memory_id, reason_code, deleted_item_count,
                    deleted_version_count, deleted_candidate_audit_count,
                    deleted_search_index_count, deleted_vector_count
                 ) VALUES (?1, ?2, 'user_requested', ?3, ?4, ?5, ?6, ?7)",
                params![
                    deletion_audit_id,
                    requested_id,
                    deleted_item_count as i64,
                    deleted_version_count as i64,
                    deleted_candidate_audit_count as i64,
                    deleted_search_index_count as i64,
                    deleted_vector_count as i64,
                ],
            )
            .map_err(|error| format!("无法写入删除审计元数据：{error}"))?;
        transaction
            .commit()
            .map_err(|error| format!("无法提交记忆彻底删除事务：{error}"))?;

        let cleanup_warning = connection
            .execute_batch(
                "PRAGMA wal_checkpoint(TRUNCATE); VACUUM; PRAGMA wal_checkpoint(TRUNCATE);",
            )
            .err()
            .map(|error| format!("正文已删除，但数据库空间整理未完成：{error}"));

        Ok(MemoryDeletionReceipt {
            deleted_item_count,
            deleted_version_count,
            deleted_candidate_audit_count,
            deleted_search_index_count,
            deleted_vector_count,
            cleanup_warning,
        })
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

fn memory_lineage_ids(
    transaction: &Transaction<'_>,
    requested_id: &str,
) -> Result<Vec<String>, String> {
    let mut statement = transaction
        .prepare("SELECT id, supersedes_id FROM memory_items")
        .map_err(|error| format!("无法读取记忆修订链：{error}"))?;
    let records = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
        })
        .map_err(|error| format!("无法查询记忆修订链：{error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("无法解析记忆修订链：{error}"))?;
    if !records.iter().any(|(id, _)| id == requested_id) {
        return Err("待删除的记忆不存在。".to_string());
    }

    let mut lineage_ids = HashSet::from([requested_id.to_string()]);
    loop {
        let mut changed = false;
        for (id, supersedes_id) in &records {
            let connects_to_lineage = lineage_ids.contains(id)
                || supersedes_id
                    .as_ref()
                    .is_some_and(|parent_id| lineage_ids.contains(parent_id));
            if connects_to_lineage {
                changed |= lineage_ids.insert(id.clone());
                if let Some(parent_id) = supersedes_id {
                    changed |= lineage_ids.insert(parent_id.clone());
                }
            }
        }
        if !changed {
            break;
        }
    }

    let mut ids = lineage_ids.into_iter().collect::<Vec<_>>();
    ids.sort();
    Ok(ids)
}

fn ensure_memory_chain_has_no_residue(
    transaction: &Transaction<'_>,
    lineage_ids: &[String],
) -> Result<(), String> {
    for memory_id in lineage_ids {
        let residue: i64 = transaction
            .query_row(
                "SELECT
                    (SELECT COUNT(*) FROM memory_items WHERE id = ?1)
                    + (SELECT COUNT(*) FROM memory_versions WHERE memory_id = ?1)
                    + (SELECT COUNT(*) FROM memory_candidate_audits WHERE memory_id = ?1)
                    + (SELECT COUNT(*) FROM memory_fts WHERE memory_id = ?1)
                    + (SELECT COUNT(*) FROM memory_embeddings WHERE memory_id = ?1)
                    + (SELECT COUNT(*) FROM memory_vec WHERE memory_id = ?1)",
                params![memory_id],
                |row| row.get(0),
            )
            .map_err(|error| format!("无法校验记忆删除残留：{error}"))?;
        if residue != 0 {
            return Err("记忆彻底删除检测到正文或索引残留，已回滚。".to_string());
        }
    }
    Ok(())
}

pub(crate) fn ensure_search_index(connection: &mut Connection) -> Result<(), String> {
    if search_index_is_current(connection)? {
        return Ok(());
    }

    let active_memories = list_active_memory_search_fields(connection)?;
    let transaction = connection
        .transaction()
        .map_err(|error| format!("无法开启记忆索引重建事务：{error}"))?;
    transaction
        .execute("DELETE FROM memory_fts", [])
        .map_err(|error| format!("无法清空记忆关键词索引：{error}"))?;
    for (memory_id, subject, content) in active_memories {
        insert_memory_search_index(&transaction, &memory_id, &subject, &content)?;
    }
    transaction
        .commit()
        .map_err(|error| format!("无法提交记忆索引重建事务：{error}"))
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

fn upsert_memory_search_index(
    transaction: &Transaction<'_>,
    memory_id: &str,
) -> Result<(), String> {
    let search_fields = transaction
        .query_row(
            "SELECT subject, content FROM memory_items WHERE id = ?1 AND status = 'active'",
            params![memory_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(|error| format!("无法读取待索引记忆：{error}"))?
        .ok_or_else(|| "待索引记忆不存在或不是有效状态。".to_string())?;
    remove_memory_search_index(transaction, memory_id)?;
    insert_memory_search_index(transaction, memory_id, &search_fields.0, &search_fields.1)
}

fn remove_memory_search_index(
    transaction: &Transaction<'_>,
    memory_id: &str,
) -> Result<(), String> {
    transaction
        .execute(
            "DELETE FROM memory_fts WHERE memory_id = ?1",
            params![memory_id],
        )
        .map_err(|error| format!("无法移除记忆关键词索引：{error}"))?;
    Ok(())
}

fn remove_memory_vector_index(
    transaction: &Transaction<'_>,
    memory_id: &str,
) -> Result<(), String> {
    let vector_rowid = transaction
        .query_row(
            "SELECT vector_rowid FROM memory_embeddings WHERE memory_id = ?1",
            params![memory_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(|error| format!("无法读取记忆向量元数据：{error}"))?;
    if let Some(vector_rowid) = vector_rowid {
        transaction
            .execute(
                "DELETE FROM memory_vec WHERE rowid = ?1",
                params![vector_rowid],
            )
            .map_err(|error| format!("无法移除记忆向量索引：{error}"))?;
        transaction
            .execute(
                "DELETE FROM memory_embeddings WHERE memory_id = ?1",
                params![memory_id],
            )
            .map_err(|error| format!("无法移除记忆向量元数据：{error}"))?;
    }
    Ok(())
}

fn insert_memory_search_index(
    transaction: &Transaction<'_>,
    memory_id: &str,
    subject: &str,
    content: &str,
) -> Result<(), String> {
    transaction
        .execute(
            "INSERT INTO memory_fts (memory_id, subject, content, search_terms)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                memory_id,
                subject,
                content,
                build_search_terms(subject, content)
            ],
        )
        .map_err(|error| format!("无法写入记忆关键词索引：{error}"))?;
    Ok(())
}

fn search_index_is_current(connection: &Connection) -> Result<bool, String> {
    connection
        .query_row(
            "SELECT
                (SELECT COUNT(*) FROM memory_fts) =
                    (SELECT COUNT(*) FROM memory_items WHERE status = 'active')
                AND NOT EXISTS (
                    SELECT 1
                    FROM memory_items AS item
                    WHERE item.status = 'active'
                      AND NOT EXISTS (
                          SELECT 1 FROM memory_fts WHERE memory_id = item.id
                      )
                )
                AND NOT EXISTS (
                    SELECT 1
                    FROM memory_fts
                    WHERE NOT EXISTS (
                        SELECT 1 FROM memory_items AS item
                        WHERE item.id = memory_fts.memory_id AND item.status = 'active'
                    )
                )",
            [],
            |row| row.get(0),
        )
        .map_err(|error| format!("无法检查记忆关键词索引完整性：{error}"))
}

fn list_active_memory_search_fields(
    connection: &Connection,
) -> Result<Vec<(String, String, String)>, String> {
    let mut statement = connection
        .prepare("SELECT id, subject, content FROM memory_items WHERE status = 'active'")
        .map_err(|error| format!("无法读取待重建记忆索引：{error}"))?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|error| format!("无法查询待重建记忆索引：{error}"))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("待重建记忆索引记录解析失败：{error}"))
}

fn build_search_match_expression(query: &str) -> Result<String, String> {
    if query.chars().count() > MAX_SEARCH_QUERY_CHARS {
        return Err(format!(
            "记忆检索关键词长度不能超过 {MAX_SEARCH_QUERY_CHARS} 个字符。"
        ));
    }
    if !query.chars().all(|character| {
        is_han_character(character)
            || character.is_ascii_alphanumeric()
            || character.is_whitespace()
    }) {
        return Err("记忆检索关键词只能包含汉字、英文、数字和空白。".to_string());
    }

    let terms = collect_search_terms(&[query]);
    if terms.is_empty() {
        return Err("记忆检索关键词至少需要两个汉字或一个两位以上英文/数字词。".to_string());
    }
    if terms.iter().any(|term| is_fts_operator(term)) {
        return Err("记忆检索关键词不能使用 FTS 运算符。".to_string());
    }

    Ok(terms
        .into_iter()
        .map(|term| format!("search_terms:\"{term}\""))
        .collect::<Vec<_>>()
        .join(" AND "))
}

fn build_search_terms(subject: &str, content: &str) -> String {
    collect_search_terms(&[subject, content]).join(" ")
}

fn collect_search_terms(parts: &[&str]) -> Vec<String> {
    let mut terms = Vec::new();
    for part in parts {
        let mut han_run = String::new();
        let mut ascii_run = String::new();
        for character in part.chars() {
            if is_han_character(character) {
                append_ascii_search_term(&mut ascii_run, &mut terms);
                han_run.push(character);
            } else if character.is_ascii_alphanumeric() {
                append_han_bigrams(&mut han_run, &mut terms);
                ascii_run.push(character.to_ascii_lowercase());
            } else {
                append_han_bigrams(&mut han_run, &mut terms);
                append_ascii_search_term(&mut ascii_run, &mut terms);
            }
        }
        append_han_bigrams(&mut han_run, &mut terms);
        append_ascii_search_term(&mut ascii_run, &mut terms);
    }
    terms
}

fn append_han_bigrams(run: &mut String, terms: &mut Vec<String>) {
    let characters = run.chars().collect::<Vec<_>>();
    for pair in characters.windows(2) {
        terms.push(pair.iter().collect());
    }
    run.clear();
}

fn append_ascii_search_term(run: &mut String, terms: &mut Vec<String>) {
    if run.len() >= 2 {
        terms.push(std::mem::take(run));
    } else {
        run.clear();
    }
}

fn is_han_character(character: char) -> bool {
    matches!(
        character,
        '\u{3400}'..='\u{4dbf}'
            | '\u{4e00}'..='\u{9fff}'
            | '\u{f900}'..='\u{faff}'
            | '\u{20000}'..='\u{2ebef}'
    )
}

fn is_fts_operator(term: &str) -> bool {
    matches!(term, "and" | "or" | "not" | "near")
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

fn validate_embedding_model_id(model_id: &str) -> Result<(), String> {
    validate_required("嵌入模型 ID", model_id, MAX_EMBEDDING_MODEL_ID_CHARS)?;
    if model_id.chars().all(|character| {
        character.is_ascii_lowercase()
            || character.is_ascii_digit()
            || matches!(character, '-' | '_' | '.')
    }) {
        Ok(())
    } else {
        Err("嵌入模型 ID 只能使用小写英文、数字、连字符、下划线和点。".to_string())
    }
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
