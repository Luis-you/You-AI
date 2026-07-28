use crate::emotion::EmotionAppraisal;
use serde::Serialize;

const TRUST_BASELINE: f32 = 0.5;
const FAMILIARITY_BASELINE: f32 = 0.0;
const FATIGUE_BASELINE: f32 = 0.0;
const CURIOSITY_BASELINE: f32 = 0.25;

const TRUST_HALF_LIFE_MS: u64 = 180 * 24 * 60 * 60 * 1_000;
const FAMILIARITY_HALF_LIFE_MS: u64 = 180 * 24 * 60 * 60 * 1_000;
const FATIGUE_HALF_LIFE_MS: u64 = 6 * 60 * 60 * 1_000;
const CURIOSITY_HALF_LIFE_MS: u64 = 7 * 24 * 60 * 60 * 1_000;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RelationshipState {
    pub(crate) trust: f32,
    pub(crate) familiarity: f32,
    pub(crate) fatigue: f32,
    pub(crate) curiosity: f32,
    pub(crate) updated_at_ms: u64,
    pub(crate) last_source: RelationshipSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RelationshipSource {
    Initial,
    Warmth,
    Embarrassment,
    Delight,
    Concern,
    Frustration,
}

impl RelationshipState {
    pub(crate) fn baseline(now_ms: u64) -> Self {
        Self {
            trust: TRUST_BASELINE,
            familiarity: FAMILIARITY_BASELINE,
            fatigue: FATIGUE_BASELINE,
            curiosity: CURIOSITY_BASELINE,
            updated_at_ms: now_ms,
            last_source: RelationshipSource::Initial,
        }
    }

    pub(crate) fn advanced_to(&self, now_ms: u64) -> Self {
        let elapsed_ms = now_ms.saturating_sub(self.updated_at_ms);
        Self {
            trust: decay(self.trust, TRUST_BASELINE, elapsed_ms, TRUST_HALF_LIFE_MS),
            familiarity: decay(
                self.familiarity,
                FAMILIARITY_BASELINE,
                elapsed_ms,
                FAMILIARITY_HALF_LIFE_MS,
            ),
            fatigue: decay(
                self.fatigue,
                FATIGUE_BASELINE,
                elapsed_ms,
                FATIGUE_HALF_LIFE_MS,
            ),
            curiosity: decay(
                self.curiosity,
                CURIOSITY_BASELINE,
                elapsed_ms,
                CURIOSITY_HALF_LIFE_MS,
            ),
            updated_at_ms: now_ms,
            last_source: self.last_source,
        }
    }

    pub(crate) fn apply_appraisal(&self, appraisal: EmotionAppraisal) -> Option<Self> {
        let (trust, familiarity, fatigue, curiosity, last_source) = match appraisal {
            EmotionAppraisal::None => return None,
            EmotionAppraisal::Warmth => (
                self.trust + 0.015,
                self.familiarity + 0.01,
                self.fatigue,
                self.curiosity,
                RelationshipSource::Warmth,
            ),
            EmotionAppraisal::Embarrassment => (
                self.trust,
                self.familiarity + 0.015,
                self.fatigue,
                self.curiosity,
                RelationshipSource::Embarrassment,
            ),
            EmotionAppraisal::Delight => (
                self.trust + 0.01,
                self.familiarity + 0.01,
                self.fatigue,
                self.curiosity + 0.02,
                RelationshipSource::Delight,
            ),
            EmotionAppraisal::Concern => (
                self.trust,
                self.familiarity,
                self.fatigue,
                self.curiosity + 0.01,
                RelationshipSource::Concern,
            ),
            EmotionAppraisal::Frustration => (
                self.trust,
                self.familiarity,
                self.fatigue + 0.03,
                self.curiosity,
                RelationshipSource::Frustration,
            ),
        };
        Some(Self {
            trust: trust.clamp(0.0, 1.0),
            familiarity: familiarity.clamp(0.0, 1.0),
            fatigue: fatigue.clamp(0.0, 1.0),
            curiosity: curiosity.clamp(0.0, 1.0),
            updated_at_ms: self.updated_at_ms,
            last_source,
        })
    }
}

impl RelationshipSource {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Initial => "initial",
            Self::Warmth => "warmth",
            Self::Embarrassment => "embarrassment",
            Self::Delight => "delight",
            Self::Concern => "concern",
            Self::Frustration => "frustration",
        }
    }

    pub(crate) fn parse(value: &str) -> Result<Self, String> {
        match value {
            "initial" => Ok(Self::Initial),
            "warmth" => Ok(Self::Warmth),
            "embarrassment" => Ok(Self::Embarrassment),
            "delight" => Ok(Self::Delight),
            "concern" => Ok(Self::Concern),
            "frustration" => Ok(Self::Frustration),
            _ => Err("关系状态来源无效。".to_string()),
        }
    }
}

fn decay(value: f32, baseline: f32, elapsed_ms: u64, half_life_ms: u64) -> f32 {
    let remaining = 0.5_f32.powf(elapsed_ms as f32 / half_life_ms as f32);
    (baseline + (value - baseline) * remaining).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantic_appraisals_are_the_only_relationship_input() {
        let state = RelationshipState::baseline(1_000);
        assert!(state.apply_appraisal(EmotionAppraisal::None).is_none());

        let updated = state
            .apply_appraisal(EmotionAppraisal::Delight)
            .expect("delight changes relationship state");
        assert_eq!(updated.last_source, RelationshipSource::Delight);
        assert!(updated.trust > state.trust);
        assert!(updated.curiosity > state.curiosity);
    }

    #[test]
    fn fatigue_decays_faster_than_long_term_trust() {
        let state = RelationshipState {
            trust: 0.8,
            familiarity: 0.5,
            fatigue: 0.8,
            curiosity: 0.8,
            updated_at_ms: 0,
            last_source: RelationshipSource::Frustration,
        };
        let advanced = state.advanced_to(FATIGUE_HALF_LIFE_MS);

        assert!(advanced.fatigue < 0.5);
        assert!(advanced.trust > 0.79);
    }
}
