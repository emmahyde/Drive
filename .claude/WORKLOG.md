# WORKLOG — wave1/1.1-telemetry

## 2026-06-09

### Task: 1.1-telemetry — no-op record_event; drop Sentry/RudderStack features + log bridge

**Governing:** ADR-0005 (`docs/adr/0005-remove-telemetry.md`)

**Decision:** No-op the telemetry chokepoint at `warpui_core::telemetry::record_event`; remove the SentryLogger bridge from `warp_logging`; drop the `crash_reporting` feature from `warp_logging/Cargo.toml` and the `warp_logging/crash_reporting` sub-activation from `app/Cargo.toml`.

**Files changed:**

- `crates/warpui_core/src/telemetry/mod.rs` — replaced all `record_*` with empty bodies; `flush_events` returns `Vec::new()`; macros reduced to `{{}}`; `EventStore`/`flush_events` retained for caller compat. Added 3 failing tests first (TDD), then implemented.
- `crates/warp_logging/src/native.rs` — removed `sentry_log_filter` fn (lines 478-502 original) and the `#[cfg(feature = "crash_reporting")]` SentryLogger bridge block (lines 613-623 original); unconditional `base_logger.init()` now always runs.
- `crates/warp_logging/Cargo.toml` — removed optional `sentry`/`sentry-log` deps and `crash_reporting` feature.
- `app/Cargo.toml` — removed `"warp_logging/crash_reporting"` from the `crash_reporting` feature list.
- `crates/warp_logging/src/native_tests.rs` — added `crash_reporting_feature_is_absent` test.

**Test results:** 21 warp_logging + 287 warpui_core passing; 0 failures.

**Verification:** `per-crate-green` (`warpui_core` and `warp_logging` do not depend on `warpui`/Metal).

---

## 2026-06-09 (round 2)

### Task: fix CRITICAL + HIGH defects in 1.1-telemetry

**Defects addressed:**

1. CRITICAL — `TelemetryApi::new()` called `http_client::Client::new_for_test()` gated `#[cfg(feature = "test-util")]`; production build broken.
2. HIGH — `send_batch_messages_to_rudder` / `send_rudder_request` were fully compiled in release builds; runtime-only guard insufficient per ADR-0005.

**Decision:** Drop the `client` field from `TelemetryApi` entirely (unit struct). Delete `send_batch_messages_to_rudder`, `send_rudder_request`, and the `flush_events` call-through to them. Egress guarantee is now structural.

**Files changed:**

- `app/src/server/telemetry/mod.rs` — `TelemetryApi` reduced to unit struct; removed `client` field, `send_batch_messages_to_rudder`, `send_rudder_request`; `flush_events` drains and discards; `flush_and_persist_events_at_path` skips write on empty queue; `send_telemetry_event` discards via `create_event` no-op.
- `app/src/server/server_api.rs` line 416 — removed `&mut telemetry_api.client` from `network_logging::init` call (field no longer exists).
- `app/src/server/telemetry/mod_tests.rs` — added `telemetry_api_has_no_client_field` compile-time structural test.

**Commit:** `2e8ca75`

**Verification:** `deferred-metal-blocked` — `app`/`warp` crate transitively depends on `warpui`; `cargo check -p http_client` green; full app check deferred pending Xcode.
