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
const MAX_LIST_LIMIT: usize = 200;
const MAX_SEARCH_QUERY_CHARS: usize = 256;
const MAX_EMBEDDING_MODEL_ID_CHARS: usize = 128;
const MAX_AUDIT_REASON_CODE_CHARS: usize = 64;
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
pub struct NewMemory<'a> {
    pub memory_type: &'a str,
    pub content: &'a str,
    pub subject: &'a str,
    pub source_event_id: Option<&'a str>,
    pub confidence: f64,
    pub importance: f64,
    pub sensitivity: &'a str,
    pub valid_from: Option<&'a str>,
    pub valid_to: Option<&'a str>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryRecord {
    pub id: String,
    pub memory_type: String,
    pub content: String,
    pub subject: String,
    pub source_event_id: Option<String>,
    pub confidence: f64,
    pub importance: f64,
    pub sensitivity: String,
    pub valid_from: String,
    pub valid_to: Option<String>,
    pub supersedes_id: Option<String>,
    pub last_recalled_at: Option<String>,
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
    pub deleted_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryDeletionReceipt {
    pub deleted_item_count: usize,
    pub deleted_version_count: usize,
    pub deleted_candidate_audit_count: usize,
    pub deleted_search_index_count: usize,
    pub deleted_vector_count: usize,
    pub cleanup_warning: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct PendingMemoryEmbedding {
    pub(crate) memory_id: String,
    pub subject: String,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct MemoryCandidateAudit<'a> {
    pub hermes_session_id: Option<&'a str>,
    pub conversation_id: Option<&'a str>,
    pub source_user_message_id: Option<&'a str>,
    pub source_assistant_message_id: Option<&'a str>,
    pub decision: &'a str,
    pub reason_code: &'a str,
    pub extractor: &'a str,
}

impl Storage {
    #[cfg(test)]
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

    pub fn create_memory_with_candidate_audit(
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
        // AG-008：同主题（type + 归一化 subject）但内容实质不同的新事实，自动挂
        // 替代链（旧记忆 superseded），避免同一主题出现两条互相矛盾的 active 记忆
        // （supersede 链只处理显式纠正，管不住这种静默冲突）。
        let conflict_existing = find_active_subject_conflict(&transaction, &memory)?;
        let supersedes_id = conflict_existing.as_ref().map(|record| record.id.clone());

        insert_memory(&transaction, &memory_id, &memory, supersedes_id.as_deref())?;
        let saved = read_memory(&transaction, &memory_id)?
            .ok_or_else(|| "候选记忆创建后立即读取失败。".to_string())?;
        if let Some(old) = &conflict_existing {
            let old_version_id = new_record_id()?;
            // 用新记录落库后的 valid_from（COALESCE 已解析具体时刻），不得在
            // UPDATE 里写 'now' 字面量——CHECK 约束里的 julianday('now') 会被
            // SQLite 判为非确定性而拒绝整句。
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
                    params![old.id, saved.valid_from],
                )
                .map_err(|error| format!("无法标记同主题旧记忆为已替代：{error}"))?;
            if updated != 1 {
                return Err("同主题旧记忆状态已变化，候选写入中止。".to_string());
            }
            append_memory_version(
                &transaction,
                &old_version_id,
                &old.id,
                "superseded",
                Some(SUBJECT_CONFLICT_REASON),
            )?;
            remove_memory_search_index(&transaction, &old.id)?;
            remove_memory_vector_index(&transaction, &old.id)?;
        }
        append_memory_version(&transaction, &version_id, &memory_id, "created", None)?;
        upsert_memory_search_index(&transaction, &memory_id)?;
        insert_memory_candidate_audit(&transaction, &audit_id, &audit, Some(&memory_id))?;
        transaction
            .commit()
            .map_err(|error| format!("无法提交记忆候选写入事务：{error}"))?;
        Ok(saved)
    }

    pub fn search_active_memories(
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

    pub fn search_active_memories_by_vector(
        &self,
        model_id: &str,
        embedding: &[f32],
        limit: usize,
    ) -> Result<Vec<MemoryRecord>, String> {
        validate_embedding_model_id(model_id)?;
        if !(1..=MAX_LIST_LIMIT).contains(&limit) {
            return Err(format!("记忆查询数量必须在 1 到 {MAX_LIST_LIMIT} 之间。"));
        }
        if !valid_embedding(embedding) {
            return Err(format!(
                "检索向量必须包含 {EMBEDDING_DIMENSION} 个有限数值。"
            ));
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
                 JOIN memory_embeddings AS meta ON meta.vector_rowid = memory_vec.rowid
                 JOIN memory_items AS item ON item.id = meta.memory_id
                 WHERE meta.model_id = ?1 AND item.status = 'active'
                 ORDER BY vec_distance_L2(memory_vec.embedding, ?2)
                 LIMIT ?3",
            )
            .map_err(|error| format!("无法准备记忆向量检索：{error}"))?;
        let rows = statement
            .query_map(params![model_id, embedding_json, limit as i64], map_memory)
            .map_err(|error| format!("无法执行记忆向量检索：{error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("记忆向量检索记录解析失败：{error}"))
    }

    pub fn has_active_memory_embeddings(&self, model_id: &str) -> Result<bool, String> {
        validate_embedding_model_id(model_id)?;
        self.connection()
            .query_row(
                "SELECT EXISTS(
                    SELECT 1
                    FROM memory_embeddings
                    WHERE model_id = ?1
                )",
                params![model_id],
                |row| row.get::<_, bool>(0),
            )
            .map_err(|error| format!("无法检查记忆向量索引：{error}"))
    }

    pub(crate) fn update_last_recalled_at(&self, memory_ids: &[String]) -> Result<usize, String> {
        if memory_ids.is_empty() {
            return Ok(0);
        }
        for id in memory_ids {
            validate_record_id(id)?;
        }
        let now = current_iso_timestamp();
        let mut connection = self.connection();
        let transaction = connection
            .transaction()
            .map_err(|error| format!("无法开启记忆召回时间更新事务：{error}"))?;
        let mut updated = 0;
        for id in memory_ids {
            updated += transaction
                .execute(
                    "UPDATE memory_items
                     SET last_recalled_at = ?1
                     WHERE id = ?2 AND status = 'active'",
                    params![now, id],
                )
                .map_err(|error| format!("无法更新记忆召回时间：{error}"))?;
        }
        transaction
            .commit()
            .map_err(|error| format!("无法提交记忆召回时间更新事务：{error}"))?;
        Ok(updated)
    }

    pub(crate) fn record_memory_recall_events(
        &self,
        hermes_session_id: &str,
        memory_ids: &[String],
    ) -> Result<(), String> {
        if memory_ids.is_empty() {
            return Ok(());
        }
        if hermes_session_id.trim().is_empty() || hermes_session_id.len() > 128 {
            return Err("Hermes 会话标识无效。".to_string());
        }
        for id in memory_ids {
            validate_record_id(id)?;
        }
        let mut connection = self.connection();
        let transaction = connection
            .transaction()
            .map_err(|error| format!("无法开启记忆召回事件记录事务：{error}"))?;
        for memory_id in memory_ids {
            let event_id = new_record_id()?;
            transaction
                .execute(
                    "INSERT OR IGNORE INTO memory_recall_events (
                        id, hermes_session_id, memory_id
                     ) VALUES (?1, ?2, ?3)",
                    params![event_id, hermes_session_id, memory_id],
                )
                .map_err(|error| format!("无法写入记忆召回事件：{error}"))?;
        }
        transaction
            .commit()
            .map_err(|error| format!("无法提交记忆召回事件记录事务：{error}"))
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
    pub fn index_pending_memory_embeddings(&self, limit: usize) -> Result<usize, String> {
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

    pub fn hard_delete_memory_chain(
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
            // 召回事件也引用 memory_items（RESTRICT），漏清会导致被召回过的记忆无法彻底删除。
            transaction
                .execute(
                    "DELETE FROM memory_recall_events WHERE memory_id = ?1",
                    params![memory_id],
                )
                .map_err(|error| format!("无法清除记忆召回记录：{error}"))?;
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

fn build_search_terms(subject: &str, content: &str) -> String {
    collect_search_terms(&[subject, content]).join(" ")
}

fn build_search_match_expression(query: &str) -> Result<String, String> {
    if query.trim().is_empty() {
        return Err("检索词不能为空。".to_string());
    }
    if query.chars().count() > MAX_SEARCH_QUERY_CHARS {
        return Err(format!("检索词不能超过 {MAX_SEARCH_QUERY_CHARS} 个字符。"));
    }
    let terms = collect_search_terms(&[query])
        .into_iter()
        .filter(|term| !term.is_empty())
        .map(|term| escape_fts5_term(&term))
        .collect::<Vec<_>>();
    if terms.is_empty() {
        return Err("检索词无效。".to_string());
    }
    Ok(terms.join(" AND "))
}

fn escape_fts5_term(term: &str) -> String {
    let escaped = term.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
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
    accepted_context: Option<&str>,
) -> Result<(), String> {
    validate_enum("提炼决策", audit.decision, CANDIDATE_DECISIONS)?;
    validate_required("提炼原因码", audit.reason_code, MAX_AUDIT_REASON_CODE_CHARS)?;
    validate_enum("提炼器", audit.extractor, CANDIDATE_EXTRACTORS)?;
    if let Some(id) = audit.hermes_session_id {
        validate_required("Hermes 会话 ID", id, 128)?;
    }
    if let Some(id) = audit.conversation_id {
        validate_record_id(id)?;
    }
    if let Some(id) = audit.source_user_message_id {
        validate_record_id(id)?;
    }
    if let Some(id) = audit.source_assistant_message_id {
        validate_record_id(id)?;
    }
    if accepted_context.is_some() && audit.decision != "accepted" {
        return Err("创建记忆时提炼决策必须是 accepted。".to_string());
    }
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
                id, hermes_session_id, conversation_id, source_user_message_id,
                source_assistant_message_id, memory_id, decision, reason_code, extractor
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                audit_id,
                audit.hermes_session_id,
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

fn normalize_memory_key_part(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .flat_map(char::to_lowercase)
        .collect()
}

fn has_active_memory_duplicate(
    connection: &Connection,
    canonical_key: &str,
) -> Result<bool, String> {
    connection
        .query_row(
            "SELECT EXISTS(
                SELECT 1
                FROM memory_items
                WHERE status = 'active' AND canonical_key = ?1
            )",
            params![canonical_key],
            |row| row.get::<_, bool>(0),
        )
        .map_err(|error| format!("无法检查重复记忆：{error}"))
}

// AG-008：同主题记忆矛盾检测——type+归一化 subject 相同但内容实质不同时，
// 新事实自动替代旧事实（supersede 链），不再静默并存两条矛盾记忆。
/// 内容相似度低于该值即视为「实质不同」（自动替代阈值）。
const SUBJECT_CONFLICT_SIMILARITY: f64 = 0.85;
/// 写入 memory_versions 的固定替代原因（保持简短，兼容 change_reason 长度约束）。
const SUBJECT_CONFLICT_REASON: &str = "同主题内容冲突，新版本自动替代";

/// 字符二元组 Jaccard 相似度（中文内容的轻量相似度基线，无外部依赖）。
pub(crate) fn content_similarity(a: &str, b: &str) -> f64 {
    fn grams(text: &str) -> std::collections::HashSet<(char, char)> {
        let chars: Vec<char> = text.chars().filter(|ch| !ch.is_whitespace()).collect();
        match chars.len() {
            0 => std::collections::HashSet::new(),
            1 => [(chars[0], '\0')].into_iter().collect(),
            _ => chars.windows(2).map(|window| (window[0], window[1])).collect(),
        }
    }
    let (ga, gb) = (grams(a), grams(b));
    if ga.is_empty() || gb.is_empty() {
        return if ga.is_empty() && gb.is_empty() { 1.0 } else { 0.0 };
    }
    let intersection = ga.intersection(&gb).count();
    intersection as f64 / (ga.len() + gb.len() - intersection).max(1) as f64
}

/// 查找与候选同主题（type + 归一化 subject）但内容实质不同的活跃记忆，
/// 返回最近更新的一条（无冲突返回 None）。
fn find_active_subject_conflict(
    connection: &Connection,
    memory: &NewMemory<'_>,
) -> Result<Option<MemoryRecord>, String> {
    let mut statement = connection
        .prepare(
            "SELECT item.id, item.type, item.content, item.subject, item.source_event_id,
                    item.confidence, item.importance, item.sensitivity, item.valid_from,
                    item.valid_to, item.supersedes_id, item.last_recalled_at, item.status,
                    item.created_at, item.updated_at, item.deleted_at
             FROM memory_items AS item
             WHERE item.status = 'active' AND item.type = ?1 AND lower(trim(item.subject)) = lower(trim(?2))
             ORDER BY item.updated_at DESC, item.id
             LIMIT 8",
        )
        .map_err(|error| format!("无法准备同主题记忆检索：{error}"))?;
    let rows = statement
        .query_map(params![memory.memory_type, memory.subject], map_memory)
        .map_err(|error| format!("无法执行同主题记忆检索：{error}"))?;
    let candidates = rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("同主题记忆记录解析失败：{error}"))?;
    Ok(candidates
        .into_iter()
        .find(|record| content_similarity(&record.content, memory.content) < SUBJECT_CONFLICT_SIMILARITY))
}

fn current_iso_timestamp() -> String {
    let now = time::OffsetDateTime::now_utc();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        now.year(),
        now.month() as u8,
        now.day(),
        now.hour(),
        now.minute(),
        now.second(),
        now.millisecond(),
    )
}
