use serde::Serialize;
use std::{sync::Mutex, time::Duration};

const PAD_MIN: f32 = -1.0;
const PAD_MAX: f32 = 1.0;
const MAX_EVENT_DELTA: f32 = 0.12;
const DECAY_HALF_LIFE: Duration = Duration::from_secs(15 * 60);

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub(crate) struct PadState {
    pub(crate) pleasure: f32,
    pub(crate) arousal: f32,
    pub(crate) dominance: f32,
}

impl PadState {
    fn clamped(self) -> Self {
        Self {
            pleasure: self.pleasure.clamp(PAD_MIN, PAD_MAX),
            arousal: self.arousal.clamp(PAD_MIN, PAD_MAX),
            dominance: self.dominance.clamp(PAD_MIN, PAD_MAX),
        }
    }

    fn is_finite(self) -> bool {
        self.pleasure.is_finite() && self.arousal.is_finite() && self.dominance.is_finite()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct EmotionEvent {
    delta: PadState,
}

impl EmotionEvent {
    fn new(delta: PadState) -> Result<Self, &'static str> {
        if !delta.is_finite() {
            return Err("PAD event delta must be finite");
        }
        if [delta.pleasure, delta.arousal, delta.dominance]
            .into_iter()
            .any(|value| value.abs() > MAX_EVENT_DELTA)
        {
            return Err("PAD event delta exceeds the per-event limit");
        }
        Ok(Self { delta })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct EmotionEngine {
    baseline: PadState,
    current: PadState,
}

impl Default for EmotionEngine {
    fn default() -> Self {
        Self {
            baseline: PadState::default(),
            current: PadState::default(),
        }
    }
}

impl EmotionEngine {
    fn apply(&mut self, event: EmotionEvent) -> PadState {
        self.current = PadState {
            pleasure: self.current.pleasure + event.delta.pleasure,
            arousal: self.current.arousal + event.delta.arousal,
            dominance: self.current.dominance + event.delta.dominance,
        }
        .clamped();
        self.current
    }

    fn decay(&mut self, elapsed: Duration) -> PadState {
        if elapsed.is_zero() {
            return self.current;
        }
        let remaining = 0.5_f32.powf(elapsed.as_secs_f32() / DECAY_HALF_LIFE.as_secs_f32());
        self.current = PadState {
            pleasure: self.baseline.pleasure
                + (self.current.pleasure - self.baseline.pleasure) * remaining,
            arousal: self.baseline.arousal
                + (self.current.arousal - self.baseline.arousal) * remaining,
            dominance: self.baseline.dominance
                + (self.current.dominance - self.baseline.dominance) * remaining,
        }
        .clamped();
        self.current
    }
}

const MIN_EXPRESSION_HOLD: Duration = Duration::from_secs(4);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) enum AvatarEmotionExpression {
    #[default]
    #[serde(rename = "neutral")]
    Neutral,
    #[serde(rename = "blush")]
    Blush,
    #[serde(rename = "starEyes")]
    StarEyes,
    #[serde(rename = "gloomy")]
    Gloomy,
    #[serde(rename = "angry")]
    Angry,
}

/// Only locally defined, structured outcomes may mutate PAD state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EmotionEventSource {
    RecoverableChatFailure,
    SemanticAppraisal(EmotionAppraisal),
}

impl EmotionEventSource {
    fn event(self) -> Option<EmotionEvent> {
        let delta = match self {
            Self::RecoverableChatFailure => PadState {
                pleasure: -0.04,
                arousal: 0.04,
                dominance: -0.02,
            },
            Self::SemanticAppraisal(appraisal) => return appraisal.event(),
        };

        Some(
            EmotionEvent::new(delta)
                .expect("structured emotion source must stay within PAD limits"),
        )
    }
}

/// The only semantic outcomes the local emotion engine accepts from an evaluator.
/// The evaluator never supplies PAD values, expression names, or free-form reasons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EmotionAppraisal {
    None,
    Warmth,
    Embarrassment,
    Delight,
    Concern,
    Frustration,
}

impl EmotionAppraisal {
    fn event(self) -> Option<EmotionEvent> {
        let delta = match self {
            Self::None => return None,
            Self::Warmth => PadState {
                pleasure: 0.02,
                arousal: 0.01,
                dominance: 0.01,
            },
            Self::Embarrassment => PadState {
                pleasure: 0.12,
                arousal: 0.03,
                dominance: -0.04,
            },
            Self::Delight => PadState {
                pleasure: 0.09,
                arousal: 0.12,
                dominance: 0.03,
            },
            Self::Concern => PadState {
                pleasure: -0.06,
                arousal: 0.04,
                dominance: -0.04,
            },
            Self::Frustration => PadState {
                pleasure: -0.08,
                arousal: 0.08,
                dominance: -0.02,
            },
        };
        Some(EmotionEvent::new(delta).expect("semantic appraisal must stay within PAD limits"))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct EmotionPresentation {
    pub(crate) pad: PadState,
    pub(crate) expression: AvatarEmotionExpression,
}

#[derive(Default)]
struct AvatarExpressionController {
    active: AvatarEmotionExpression,
    active_since: Duration,
}

impl AvatarExpressionController {
    fn resolve(&mut self, pad: PadState, now: Duration) -> AvatarEmotionExpression {
        let candidate = expression_for(pad);
        if candidate == self.active {
            return self.active;
        }
        if now.saturating_sub(self.active_since) < MIN_EXPRESSION_HOLD
            && expression_priority(candidate) <= expression_priority(self.active)
        {
            return self.active;
        }
        self.active = candidate;
        self.active_since = now;
        self.active
    }
}

fn expression_for(pad: PadState) -> AvatarEmotionExpression {
    if pad.pleasure <= -0.24 && pad.arousal >= 0.14 {
        AvatarEmotionExpression::Angry
    } else if pad.pleasure <= -0.18 {
        AvatarEmotionExpression::Gloomy
    } else if pad.pleasure >= 0.30 && pad.arousal >= 0.18 {
        AvatarEmotionExpression::StarEyes
    } else if pad.pleasure >= 0.10 {
        AvatarEmotionExpression::Blush
    } else {
        AvatarEmotionExpression::Neutral
    }
}

fn expression_priority(expression: AvatarEmotionExpression) -> u8 {
    match expression {
        AvatarEmotionExpression::Neutral => 0,
        AvatarEmotionExpression::Blush => 1,
        AvatarEmotionExpression::StarEyes | AvatarEmotionExpression::Gloomy => 2,
        AvatarEmotionExpression::Angry => 3,
    }
}

#[derive(Default)]
struct EmotionRuntimeData {
    engine: EmotionEngine,
    expression: AvatarExpressionController,
    last_updated_at: Option<Duration>,
}

impl EmotionRuntimeData {
    fn advance_to(&mut self, now: Duration) {
        if let Some(previous) = self.last_updated_at {
            self.engine.decay(now.saturating_sub(previous));
        }
        self.last_updated_at = Some(now);
    }
}

pub(crate) struct EmotionRuntime(Mutex<EmotionRuntimeData>);

impl Default for EmotionRuntime {
    fn default() -> Self {
        Self(Mutex::new(EmotionRuntimeData::default()))
    }
}

impl EmotionRuntime {
    fn snapshot(&self) -> PadState {
        self.0.lock().expect("emotion runtime lock").engine.current
    }

    fn apply(&self, event: EmotionEvent) -> PadState {
        self.0
            .lock()
            .expect("emotion runtime lock")
            .engine
            .apply(event)
    }

    fn decay(&self, elapsed: Duration) -> PadState {
        self.0
            .lock()
            .expect("emotion runtime lock")
            .engine
            .decay(elapsed)
    }

    pub(crate) fn presentation(&self, now: Duration) -> EmotionPresentation {
        let mut runtime = self.0.lock().expect("emotion runtime lock");
        runtime.advance_to(now);
        let pad = runtime.engine.current;
        EmotionPresentation {
            pad,
            expression: runtime.expression.resolve(pad, now),
        }
    }

    pub(crate) fn record(&self, source: EmotionEventSource, now: Duration) -> PadState {
        let mut runtime = self.0.lock().expect("emotion runtime lock");
        runtime.advance_to(now);
        source
            .event()
            .map(|event| runtime.engine.apply(event))
            .unwrap_or(runtime.engine.current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(pleasure: f32, arousal: f32, dominance: f32) -> EmotionEvent {
        EmotionEvent::new(PadState {
            pleasure,
            arousal,
            dominance,
        })
        .expect("valid emotion event")
    }

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 0.000_01,
            "{actual} != {expected}"
        );
    }

    #[test]
    fn event_delta_must_be_finite_and_bounded() {
        assert!(EmotionEvent::new(PadState {
            pleasure: f32::NAN,
            ..PadState::default()
        })
        .is_err());
        assert!(EmotionEvent::new(PadState {
            pleasure: MAX_EVENT_DELTA + 0.001,
            ..PadState::default()
        })
        .is_err());
    }

    #[test]
    fn one_event_cannot_cause_an_extreme_jump() {
        let runtime = EmotionRuntime::default();
        let state = runtime.apply(event(MAX_EVENT_DELTA, -MAX_EVENT_DELTA, MAX_EVENT_DELTA));

        assert_eq!(
            state,
            PadState {
                pleasure: MAX_EVENT_DELTA,
                arousal: -MAX_EVENT_DELTA,
                dominance: MAX_EVENT_DELTA,
            }
        );
    }

    #[test]
    fn state_decays_smoothly_toward_the_neutral_baseline() {
        let runtime = EmotionRuntime::default();
        runtime.apply(event(0.1, -0.08, 0.06));
        let state = runtime.decay(DECAY_HALF_LIFE);

        assert_close(state.pleasure, 0.05);
        assert_close(state.arousal, -0.04);
        assert_close(state.dominance, 0.03);
        assert_eq!(runtime.decay(Duration::ZERO), state);
    }

    #[test]
    fn the_same_event_and_time_sequence_is_reproducible() {
        fn run() -> PadState {
            let runtime = EmotionRuntime::default();
            runtime.apply(event(0.08, 0.03, 0.02));
            runtime.decay(Duration::from_secs(90));
            runtime.apply(event(-0.02, -0.04, 0.01));
            runtime.decay(Duration::from_secs(35))
        }

        assert_eq!(run(), run());
    }

    #[test]
    fn accumulated_state_stays_inside_the_pad_range() {
        let runtime = EmotionRuntime::default();
        let positive = event(MAX_EVENT_DELTA, MAX_EVENT_DELTA, MAX_EVENT_DELTA);
        for _ in 0..20 {
            runtime.apply(positive);
        }

        assert_eq!(
            runtime.snapshot(),
            PadState {
                pleasure: PAD_MAX,
                arousal: PAD_MAX,
                dominance: PAD_MAX,
            }
        );
    }

    #[test]
    fn pad_mapping_uses_only_the_supported_semantic_expressions() {
        assert_eq!(
            expression_for(PadState {
                pleasure: 0.18,
                ..PadState::default()
            }),
            AvatarEmotionExpression::Blush
        );
        assert_eq!(
            expression_for(PadState {
                pleasure: 0.32,
                arousal: 0.2,
                ..PadState::default()
            }),
            AvatarEmotionExpression::StarEyes
        );
        assert_eq!(
            expression_for(PadState {
                pleasure: -0.2,
                ..PadState::default()
            }),
            AvatarEmotionExpression::Gloomy
        );
        assert_eq!(
            expression_for(PadState {
                pleasure: -0.3,
                arousal: 0.2,
                ..PadState::default()
            }),
            AvatarEmotionExpression::Angry
        );
    }

    #[test]
    fn expression_holds_before_returning_to_neutral_but_higher_priority_can_interrupt() {
        let mut controller = AvatarExpressionController::default();
        let blush = PadState {
            pleasure: 0.2,
            ..PadState::default()
        };
        assert_eq!(
            controller.resolve(blush, Duration::from_secs(1)),
            AvatarEmotionExpression::Blush
        );
        assert_eq!(
            controller.resolve(PadState::default(), Duration::from_secs(2)),
            AvatarEmotionExpression::Blush
        );
        assert_eq!(
            controller.resolve(
                PadState {
                    pleasure: -0.3,
                    arousal: 0.2,
                    ..PadState::default()
                },
                Duration::from_secs(2),
            ),
            AvatarEmotionExpression::Angry
        );
        assert_eq!(
            controller.resolve(PadState::default(), Duration::from_secs(7)),
            AvatarEmotionExpression::Neutral
        );
    }

    #[test]
    fn expression_ids_serialize_to_avatar_manifest_keys() {
        assert_eq!(
            serde_json::to_string(&AvatarEmotionExpression::Neutral).unwrap(),
            "\"neutral\""
        );
        assert_eq!(
            serde_json::to_string(&AvatarEmotionExpression::Blush).unwrap(),
            "\"blush\""
        );
        assert_eq!(
            serde_json::to_string(&AvatarEmotionExpression::StarEyes).unwrap(),
            "\"starEyes\""
        );
        assert_eq!(
            serde_json::to_string(&AvatarEmotionExpression::Gloomy).unwrap(),
            "\"gloomy\""
        );
        assert_eq!(
            serde_json::to_string(&AvatarEmotionExpression::Angry).unwrap(),
            "\"angry\""
        );
    }

    #[test]
    fn presentation_reports_star_eyes_when_pleasure_and_arousal_are_high() {
        let runtime = EmotionRuntime::default();
        for _ in 0..3 {
            runtime.apply(event(0.10, 0.07, 0.0));
        }

        let presentation = runtime.presentation(Duration::from_secs(1));
        assert_eq!(presentation.expression, AvatarEmotionExpression::StarEyes);
        assert_eq!(
            serde_json::to_string(&presentation.expression).unwrap(),
            "\"starEyes\""
        );
    }

    #[test]
    fn structured_sources_apply_small_predefined_changes() {
        let runtime = EmotionRuntime::default();

        assert_eq!(
            runtime.record(EmotionEventSource::RecoverableChatFailure, Duration::ZERO),
            PadState {
                pleasure: -0.04,
                arousal: 0.04,
                dominance: -0.02,
            }
        );
    }

    #[test]
    fn semantic_appraisals_have_fixed_bounded_effects() {
        let runtime = EmotionRuntime::default();

        assert_eq!(
            runtime.record(
                EmotionEventSource::SemanticAppraisal(EmotionAppraisal::Embarrassment),
                Duration::ZERO,
            ),
            PadState {
                pleasure: 0.12,
                arousal: 0.03,
                dominance: -0.04,
            }
        );
        assert_eq!(
            runtime.presentation(Duration::from_secs(1)).expression,
            AvatarEmotionExpression::Blush
        );
    }

    #[test]
    fn none_appraisal_never_changes_pad() {
        let runtime = EmotionRuntime::default();

        assert_eq!(
            runtime.record(
                EmotionEventSource::SemanticAppraisal(EmotionAppraisal::None),
                Duration::ZERO,
            ),
            PadState::default()
        );
    }

    #[test]
    fn presentation_decays_recorded_events_with_explicit_time() {
        let runtime = EmotionRuntime::default();
        runtime.record(EmotionEventSource::RecoverableChatFailure, Duration::ZERO);

        let presentation = runtime.presentation(DECAY_HALF_LIFE);
        assert_close(presentation.pad.pleasure, -0.02);
        assert_close(presentation.pad.arousal, 0.02);
        assert_close(presentation.pad.dominance, -0.01);
    }
}
