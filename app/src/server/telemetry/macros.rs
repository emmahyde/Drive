/// No-op: ADR-0005 zero-egress — telemetry events are never sent to Rudderstack.
/// The underlying `TelemetryApi` is a ZST that discards all events; keeping the
/// macro names avoids 20+ call-site churn while ServerApi is still present.
#[macro_export]
macro_rules! send_telemetry_sync_from_ctx {
    ($event:expr, $ctx:expr) => {
        let _ = $event;
    };
}

/// No-op: ADR-0005 zero-egress. See [`send_telemetry_sync_from_ctx`].
#[macro_export]
macro_rules! send_telemetry_sync_from_app_ctx {
    ($event:expr, $app_ctx:expr) => {
        let _ = $event;
    };
}

/// Sends a telemetry `track` event asynchronously via the no-op warpui store.
/// Does not go through ServerApi; retained as-is since the underlying
/// `record_telemetry_on_executor!` is already a no-op queue (ADR-0005).
#[macro_export]
macro_rules! send_telemetry_on_executor {
    ($auth_state: expr, $event:expr, $executor:expr) => {
        #[allow(unused_imports)]
        use warp_core::telemetry::TelemetryEvent as _;
        let event = $event;
        if event.enablement_state().is_enabled() {
            let user_id = $auth_state.user_id().map(|uid| uid.as_string());
            let anonymous_id = $auth_state.anonymous_id();
            warpui::record_telemetry_on_executor!(
                user_id,
                anonymous_id,
                event.name().into(),
                event.payload(),
                event.contains_ugc(),
                $executor
            );
        }
    };
}
