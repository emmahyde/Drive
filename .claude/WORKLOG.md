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
