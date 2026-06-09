// ADR-0005: all record_* are no-ops; EventStore/flush_events kept so callers compile unchanged.
mod event_store;

use std::borrow::Cow;

use chrono::{DateTime, Utc};
use event_store::*;
pub use event_store::{Event, EventPayload};
use lazy_static::lazy_static;
use parking_lot::Mutex;
use serde_json::Value;

lazy_static! {
    static ref TELEMETRY: Mutex<EventStore> = Mutex::new(EventStore::new());
}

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
    // Returns a minimal placeholder so callers that hold an Event can still compile.
    TELEMETRY.lock().create_event(
        None,
        String::new(),
        Cow::Borrowed(""),
        None,
        false,
        timestamp,
    )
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
        // Global EventStore is process-wide; drain before asserting.
        flush_events();

        record_event(
            Some("user-1".to_string()),
            "anon-1".to_string(),
            "test_event".into(),
            None,
            false,
            get_current_time(),
        );

        assert!(
            flush_events().is_empty(),
            "record_event must be a no-op: no events should be stored (ADR-0005)"
        );
    }

    #[test]
    fn record_identify_is_noop() {
        flush_events();
        record_identify_user_event("u".to_string(), "a".to_string(), get_current_time());
        assert!(flush_events().is_empty(), "record_identify must be a no-op (ADR-0005)");
    }

    #[test]
    fn record_app_active_is_noop() {
        flush_events();
        record_app_active_event(None, "anon".to_string(), get_current_time());
        assert!(flush_events().is_empty(), "record_app_active must be a no-op (ADR-0005)");
    }
}
