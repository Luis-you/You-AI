use crate::{
    emotion::EmotionAppraisal,
    relationship::{RelationshipSource, RelationshipState},
};
use rusqlite::{params, OptionalExtension};

use super::Storage;

impl Storage {
    pub(crate) fn relationship_state(&self, now_ms: u64) -> Result<RelationshipState, String> {
        let connection = self.connection();
        read_state(&connection, now_ms)
    }

    pub(crate) fn record_relationship_appraisal(
        &self,
        appraisal: EmotionAppraisal,
        now_ms: u64,
    ) -> Result<RelationshipState, String> {
        let mut connection = self.connection();
        let transaction = connection
            .transaction()
            .map_err(|error| format!("无法开启关系状态事务：{error}"))?;
        let current = read_state(&transaction, now_ms)?;
        let Some(next) = current.apply_appraisal(appraisal) else {
            return Ok(current);
        };
        write_state(&transaction, &next)?;
        transaction
            .commit()
            .map_err(|error| format!("无法提交关系状态事务：{error}"))?;
        Ok(next)
    }

    pub(crate) fn reset_relationship_state(&self) -> Result<(), String> {
        self.connection()
            .execute("DELETE FROM relationship_state WHERE id = 1", [])
            .map_err(|error| format!("无法清除关系状态：{error}"))?;
        Ok(())
    }
}

fn read_state(connection: &rusqlite::Connection, now_ms: u64) -> Result<RelationshipState, String> {
    let state = connection
        .query_row(
            "SELECT trust, familiarity, fatigue, curiosity, updated_at_ms, last_source
             FROM relationship_state WHERE id = 1",
            [],
            |row| {
                let updated_at_ms = row.get::<_, i64>(4)?;
                let updated_at_ms = u64::try_from(updated_at_ms)
                    .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(4, updated_at_ms))?;
                Ok(RelationshipState {
                    trust: row.get(0)?,
                    familiarity: row.get(1)?,
                    fatigue: row.get(2)?,
                    curiosity: row.get(3)?,
                    updated_at_ms,
                    last_source: RelationshipSource::parse(&row.get::<_, String>(5)?)
                        .map_err(|_| rusqlite::Error::InvalidQuery)?,
                })
            },
        )
        .optional()
        .map_err(|error| format!("无法读取关系状态：{error}"))?;
    Ok(state
        .unwrap_or_else(|| RelationshipState::baseline(now_ms))
        .advanced_to(now_ms))
}

fn write_state(
    transaction: &rusqlite::Transaction<'_>,
    state: &RelationshipState,
) -> Result<(), String> {
    let updated_at_ms = i64::try_from(state.updated_at_ms)
        .map_err(|_| "关系状态时间超出数据库范围。".to_string())?;
    transaction
        .execute(
            "INSERT INTO relationship_state (
                id, trust, familiarity, fatigue, curiosity, updated_at_ms, last_source
             ) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                trust = excluded.trust,
                familiarity = excluded.familiarity,
                fatigue = excluded.fatigue,
                curiosity = excluded.curiosity,
                updated_at_ms = excluded.updated_at_ms,
                last_source = excluded.last_source",
            params![
                state.trust,
                state.familiarity,
                state.fatigue,
                state.curiosity,
                updated_at_ms,
                state.last_source.as_str(),
            ],
        )
        .map_err(|error| format!("无法保存关系状态：{error}"))?;
    Ok(())
}
