// ADR-0005: all record_* and create_event are no-ops; Event/EventPayload kept so callers compile.
mod event_store;

use std::borrow::Cow;

use chrono::{DateTime, Utc};
pub use event_store::{Event, EventPayload};
use serde_json::Value;

#[macro_export]
macro_rules! record_telemetry_from_ctx {
    ($user_id: expr, $anonymous_id: expr, $name:expr, $payload: expr, $contains_ugc: expr, $ctx: expr) => {{}};
}

#[macro_export]
macro_rules! record_telemetry_on_executor {
    ($user_id: expr, $anonymous_id: expr, $name:expr, $payload: expr, $contains_ugc: expr, $executor: expr) => {{}};
}

pub fn create_event(
    _user_id: Option<String>,
    _anonymous_id: String,
    _name: Cow<'static, str>,
    _payload: Option<Value>,
    _contains_ugc: bool,
    timestamp: DateTime<Utc>,
) -> Event {
    // ADR-0005: placeholder; callers that store Event still compile
    Event::zeroed(timestamp)
}

pub fn record_event(
    _user_id: Option<String>,
    _anonymous_id: String,
    _name: Cow<'static, str>,
    _payload: Option<Value>,
    _contains_ugc: bool,
    _timestamp: DateTime<Utc>,
) {
}

pub fn record_identify_user_event(
    _user_id: String,
    _anonymous_id: String,
    _timestamp: DateTime<Utc>,
) {
}

pub fn record_app_active_event(
    _user_id: Option<String>,
    _anonymous_id: String,
    _timestamp: DateTime<Utc>,
) {
}

pub fn flush_events() -> Vec<Event> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::get_current_time;

    #[test]
    fn record_event_is_noop_no_events_stored() {
        record_event(
            Some("user-1".to_string()),
            "anon-1".to_string(),
            "test_event".into(),
            None,
            false,
            get_current_time(),
        );
        assert!(flush_events().is_empty(), "record_event must be a no-op: no events should be stored (ADR-0005)");
    }

    #[test]
    fn record_identify_is_noop() {
        record_identify_user_event("u".to_string(), "a".to_string(), get_current_time());
        assert!(flush_events().is_empty(), "record_identify must be a no-op (ADR-0005)");
    }

    #[test]
    fn record_app_active_is_noop() {
        record_app_active_event(None, "anon".to_string(), get_current_time());
        assert!(flush_events().is_empty(), "record_app_active must be a no-op (ADR-0005)");
    }

    #[test]
    fn create_event_returns_zeroed_placeholder_not_caller_data() {
        // Verifies that create_event ignores all arguments and returns a zeroed Event,
        // so no real user data propagates even if a caller stores the return value.
        let now = get_current_time();
        let event = create_event(
            Some("real-user".to_string()),
            "real-anon".to_string(),
            "real_event_name".into(),
            Some(serde_json::json!({"key": "value"})),
            true,
            now,
        );
        match &event.payload {
            EventPayload::NamedEvent { user_id, anonymous_id, name, value } => {
                assert!(user_id.is_none(), "user_id must be zeroed (ADR-0005)");
                assert!(anonymous_id.is_empty(), "anonymous_id must be zeroed (ADR-0005)");
                assert!(name.is_empty(), "event name must be zeroed (ADR-0005)");
                assert!(value.is_none(), "payload value must be zeroed (ADR-0005)");
            }
            other => panic!("Expected NamedEvent placeholder, got {other:?}"),
        }
        assert!(!event.contains_ugc, "contains_ugc must be false in placeholder (ADR-0005)");
    }
}
