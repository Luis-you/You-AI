use crate::settings::ProactiveSettings;
use serde::Serialize;
use std::collections::VecDeque;

pub(crate) const SESSION_CHECK_IN_AFTER_MS: u64 = 30 * 60 * 1_000;
const MIN_DELIVERY_INTERVAL_MS: u64 = 4 * 60 * 60 * 1_000;
const DELIVERY_WINDOW_MS: u64 = 24 * 60 * 60 * 1_000;
const MAX_DELIVERIES_PER_WINDOW: usize = 2;
const RESPONSE_COOLDOWN_MS: u64 = 8 * 60 * 60 * 1_000;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProactivePrompt {
    pub(crate) id: String,
    pub(crate) reason_code: ProactiveReasonCode,
    pub(crate) message: &'static str,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ProactiveReasonCode {
    SessionCheckIn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProactiveFeedback {
    Dismiss,
    OpenChat,
}

#[derive(Default)]
pub(crate) struct ProactiveRuntime {
    session_started_at_ms: Option<u64>,
    delivery_times_ms: VecDeque<u64>,
    suppressed_until_ms: Option<u64>,
    active_prompt_id: Option<String>,
    next_prompt_sequence: u64,
}

impl ProactiveRuntime {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn poll(
        &mut self,
        settings: &ProactiveSettings,
        now_ms: u64,
        local_hour: u8,
        delivery_allowed: bool,
    ) -> Option<ProactivePrompt> {
        if !settings.enabled || !delivery_allowed || is_quiet_hour(settings, local_hour) {
            return None;
        }

        let session_started_at_ms = *self.session_started_at_ms.get_or_insert(now_ms);
        if self.active_prompt_id.is_some()
            || self.suppressed_until_ms.is_some_and(|until| now_ms < until)
            || now_ms.saturating_sub(session_started_at_ms) < SESSION_CHECK_IN_AFTER_MS
        {
            return None;
        }

        while self
            .delivery_times_ms
            .front()
            .is_some_and(|delivered_at| now_ms.saturating_sub(*delivered_at) >= DELIVERY_WINDOW_MS)
        {
            self.delivery_times_ms.pop_front();
        }
        if self.delivery_times_ms.len() >= MAX_DELIVERIES_PER_WINDOW
            || self
                .delivery_times_ms
                .back()
                .is_some_and(|last| now_ms.saturating_sub(*last) < MIN_DELIVERY_INTERVAL_MS)
        {
            return None;
        }

        self.next_prompt_sequence = self.next_prompt_sequence.wrapping_add(1).max(1);
        let prompt = ProactivePrompt {
            id: format!("session-check-in-{}", self.next_prompt_sequence),
            reason_code: ProactiveReasonCode::SessionCheckIn,
            message: "已经使用一段时间了。需要我帮你整理下一步吗？",
        };
        self.delivery_times_ms.push_back(now_ms);
        self.active_prompt_id = Some(prompt.id.clone());
        Some(prompt)
    }

    pub(crate) fn respond(
        &mut self,
        prompt_id: &str,
        feedback: ProactiveFeedback,
        now_ms: u64,
    ) -> bool {
        if self.active_prompt_id.as_deref() != Some(prompt_id) {
            return false;
        }

        self.active_prompt_id = None;
        self.suppressed_until_ms = Some(match feedback {
            ProactiveFeedback::Dismiss | ProactiveFeedback::OpenChat => {
                now_ms.saturating_add(RESPONSE_COOLDOWN_MS)
            }
        });
        true
    }
}

pub(crate) fn is_quiet_hour(settings: &ProactiveSettings, local_hour: u8) -> bool {
    if local_hour > 23 {
        return true;
    }
    if settings.quiet_start_hour < settings.quiet_end_hour {
        (settings.quiet_start_hour..settings.quiet_end_hour).contains(&local_hour)
    } else {
        local_hour >= settings.quiet_start_hour || local_hour < settings.quiet_end_hour
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enabled_settings() -> ProactiveSettings {
        ProactiveSettings {
            enabled: true,
            quiet_start_hour: 23,
            quiet_end_hour: 8,
        }
    }

    #[test]
    fn remains_silent_until_the_opted_in_session_threshold() {
        let mut runtime = ProactiveRuntime::default();
        let settings = enabled_settings();

        assert!(runtime.poll(&settings, 0, 12, true).is_none());
        assert!(runtime
            .poll(&settings, SESSION_CHECK_IN_AFTER_MS - 1, 12, true)
            .is_none());
        assert!(runtime
            .poll(&settings, SESSION_CHECK_IN_AFTER_MS, 12, true)
            .is_some());
    }

    #[test]
    fn disabled_proactive_mode_never_starts_a_session_or_delivers() {
        let mut runtime = ProactiveRuntime::default();
        let settings = ProactiveSettings::default();

        assert!(runtime
            .poll(&settings, SESSION_CHECK_IN_AFTER_MS * 2, 12, true)
            .is_none());
        assert!(runtime.session_started_at_ms.is_none());
    }

    #[test]
    fn quiet_hours_and_hidden_or_click_through_windows_cannot_deliver() {
        let mut runtime = ProactiveRuntime::default();
        let settings = enabled_settings();
        runtime.session_started_at_ms = Some(0);

        assert!(runtime
            .poll(&settings, SESSION_CHECK_IN_AFTER_MS, 23, true)
            .is_none());
        assert!(runtime
            .poll(&settings, SESSION_CHECK_IN_AFTER_MS, 12, false)
            .is_none());
        assert!(runtime
            .poll(&settings, SESSION_CHECK_IN_AFTER_MS, 12, true)
            .is_some());
    }

    #[test]
    fn response_creates_a_cooldown_and_delivery_is_rate_limited() {
        let mut runtime = ProactiveRuntime::default();
        let settings = enabled_settings();
        runtime.session_started_at_ms = Some(0);
        let first = runtime
            .poll(&settings, SESSION_CHECK_IN_AFTER_MS, 12, true)
            .expect("first prompt");

        assert!(runtime.respond(
            &first.id,
            ProactiveFeedback::Dismiss,
            SESSION_CHECK_IN_AFTER_MS,
        ));
        assert!(runtime
            .poll(
                &settings,
                SESSION_CHECK_IN_AFTER_MS + RESPONSE_COOLDOWN_MS - 1,
                12,
                true,
            )
            .is_none());
        let second = runtime
            .poll(
                &settings,
                SESSION_CHECK_IN_AFTER_MS + RESPONSE_COOLDOWN_MS,
                12,
                true,
            )
            .expect("second prompt after cooldown");
        assert!(runtime.respond(
            &second.id,
            ProactiveFeedback::OpenChat,
            SESSION_CHECK_IN_AFTER_MS + RESPONSE_COOLDOWN_MS,
        ));
        assert!(runtime
            .poll(
                &settings,
                SESSION_CHECK_IN_AFTER_MS + RESPONSE_COOLDOWN_MS * 2,
                12,
                true,
            )
            .is_none());
    }

    #[test]
    fn quiet_hours_support_a_midnight_boundary() {
        let settings = enabled_settings();

        assert!(is_quiet_hour(&settings, 23));
        assert!(is_quiet_hour(&settings, 7));
        assert!(!is_quiet_hour(&settings, 8));
        assert!(!is_quiet_hour(&settings, 22));
    }
}
