# ADR-0005: Remove analytics, telemetry, and crash reporting

- **Status:** Accepted
- **Date:** 2026-06-08
- **Deciders:** project author

## Context

Drive emits zero telemetry of any kind. Warp ships RudderStack analytics and Sentry crash reporting. We want a hard guarantee, not a config toggle that a flag could flip back on.

## Technical context

From `architecture-map.md` §8 (telemetry map):

- Two layers: ~812 `send_telemetry_from_ctx!` / `send_telemetry_from_app_ctx!` call sites → a single chokepoint `warpui_core::telemetry::record_event` → network flush `send_batch_messages_to_rudder` (`app/src/server/telemetry/mod.rs:303`).
- Sentry sits behind the `crash_reporting` / `cocoa_sentry` Cargo features, plus a `log`→Sentry bridge (`crates/warp_logging/src/native.rs:479-617`). Init at `app/src/lib.rs:1346`; collector at `:1609-1612`.
- The `Oss` channel already sets `telemetry_config` / `crash_reporting_config` to `None` — but the flush workers still spawn and a runtime flag (`WithSandboxTelemetry`) could re-enable, so config-only is fragile.

## Decision drivers

- Zero outbound events, guaranteed (not flag-dependent).
- Avoid editing 812 call sites.

## Considered options

1. **Rely on the OSS `None` config** — fragile (workers spawn; flag can toggle).
2. **No-op the chokepoint + drop the features** — silences all call sites; hard guarantee.
3. **Delete the entire `telemetry/` directory** — most thorough but more invasive than needed.

## Decision

We will **no-op `warpui_core::telemetry::record_event`** (silencing all 812 call sites without touching them), **never call `crash_reporting::init`** (`lib.rs:1346`), **drop the `sentry` / `sentry-log` / `minidumper` / `crash-handler` Cargo features** and the `SentryLogger` bridge in `warp_logging`. This is enforced by ADR-0002's egress audit test.

## Consequences

- **Positive:** hard zero-telemetry with minimal edits; survives flag toggles.
- **Negative / cost:** `PrivacySettings`' telemetry/crash fields become dead code.
- **Neutral / follow-ups:** local logging (file + console) is retained and unaffected.

## References

- `architecture-map.md` §8.
- Source: `app/src/server/telemetry/mod.rs:303`; `crates/warp_logging/src/native.rs:479-617`; `app/src/lib.rs:1346,1609-1612`.
- Related: ADR-0002 (egress invariant).
