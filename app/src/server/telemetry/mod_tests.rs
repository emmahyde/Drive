use telemetry_message::Track;
use virtual_fs::VirtualFS;
use warpui::telemetry::{Event, EventPayload};

use super::*;

#[test]
fn telemetry_api_has_no_client_field() {
    assert_eq!(
        std::mem::size_of::<TelemetryApi>(),
        0,
        "TelemetryApi must be a zero-size type (ADR-0005: no embedded HTTP client)"
    );
}

fn make_named_event(name: &'static str, contains_ugc: bool) -> Event {
    let now = warpui::time::get_current_time();
    Event {
        payload: EventPayload::NamedEvent {
            user_id: Some("user".to_string()),
            anonymous_id: "anonymous_id".to_string(),
            name: name.into(),
            value: None,
        },
        session_created_at: now,
        timestamp: now,
        contains_ugc,
    }
}

#[test]
fn test_persist_events_doesnt_include_ugc_events() {
    let telemetry_api = TelemetryApi::new();

    VirtualFS::test(
        "test_persist_events_doesnt_include_ugc_events",
        |dirs, _sandbox| {
            // record_event is a no-op (ADR-0005), so construct events directly.
            let events = vec![
                make_named_event("non UGC event name", false),
                make_named_event("UGC event name", true),
            ];

            let file_path = dirs.root().join("telemetry");
            let file = File::create(&file_path).expect("Failed to create test file");

            telemetry_api
                .persist_events_at_path(&file, 10, events)
                .expect("Should be able to persist events");

            let file_content: Vec<RudderBatchMessage> =
                serde_json::from_reader(File::open(&file_path).expect("Failed to open file"))
                    .expect("Failed to parse file");

            assert_eq!(file_content.len(), 1);

            let track = file_content[0].unwrap_track();
            assert_eq!(track.event, "non UGC event name");
        },
    );
}

impl RudderBatchMessage {
    fn unwrap_track(&self) -> &Track {
        match self {
            RudderBatchMessage::Track(track) => track,
            _ => panic!("Expected a track event"),
        }
    }
}
