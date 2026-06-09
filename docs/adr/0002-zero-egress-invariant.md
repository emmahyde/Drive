# ADR-0002: Zero-egress privacy invariant — enforced, not deleted

- **Status:** Accepted
- **Date:** 2026-06-08
- **Deciders:** project author

## Context

Drive's defining property is that it never transmits anything to *us, the distributor*, or to any party the user did not configure. Every external connection must be opt-in and user-set. Simply deleting the telemetry/sync code is necessary but insufficient — a privacy guarantee that isn't enforced and verifiable is just a hope. We want the binary to be *unable* to reach any host outside an allowlist.

## Technical context

From `architecture-map.md` §5 — egress is **not** a single chokepoint:

- Three independent client seams: the shared `http_client::Client` via `ServerApiProvider`; `TelemetryApi`'s **own** reqwest client (`app/src/server/telemetry/mod.rs:74`); and MCP's per-server reqwest clients (`crates/mcp/src/runtime.rs:86`). (`local_control` is localhost-only, not egress.)
- The best filter point for the main client is `http_client::Client::execute_inner` (`crates/http_client/src/lib.rs:356`), which already exposes a `before_request_sent` hook.
- Default emitters to eliminate: `app.warp.dev`, `rtc.app.warp.dev`, `sessions.app.warp.dev`, Firebase (`securetoken`/`identitytoolkit.googleapis.com`), RudderStack, Sentry, `releases.warp.dev`, plus on-demand `api.github.com` (LSP), `sts.amazonaws.com`, `iamcredentials.googleapis.com`.
- Build-time egress also exists (`app/build.rs` sentry-cocoa download under `cocoa_sentry`; cargo fetch).

## Decision drivers

- The guarantee must be **verifiable**, not aspirational.
- Opt-in only; the distributor is treated as an adversary by design.
- Must still allow user-chosen LLM endpoints and MCP servers.

## Considered options

1. **Delete network code only** — fast, but no ongoing guarantee; regressions silently re-introduce egress.
2. **Allowlist-enforced egress + audit test** — default-deny at the client seams; a test asserts the contacted-host set.
3. **OS-level sandbox/firewall** — strongest, but heavyweight and platform-specific.

## Decision

We will **enforce a host allowlist at `http_client::Client::execute_inner`** (default-deny), **neutralize `TelemetryApi`'s client**, and treat **MCP + LLM endpoints as allowlisted-by-design** because they are user-configured. A **CI audit test** intercepts `execute_inner`, runs `initialize_app`, and asserts the contacted-host set ⊆ {user LLM endpoint, user MCP URLs}, with explicit negative assertions for Firebase/RudderStack/Sentry after init with no credentials. Option 3 may harden this later but is not required for v1.

## Consequences

- **Positive:** a verifiable, test-enforced privacy guarantee; regressions fail CI.
- **Negative / cost:** enforcement lives in more than one place (the three seams); the allowlist + audit must be maintained as the code evolves.
- **Neutral / follow-ups:** for zero-egress *builds*, disable `cocoa_sentry` and vendor cargo deps; the allowlist is populated only from user config, never with defaults.

## References

- `architecture-map.md` §5 (egress inventory), §3 (seams).
- Source: `crates/http_client/src/lib.rs:356`; `app/src/server/telemetry/mod.rs:74`; `crates/mcp/src/runtime.rs:86`.
- Related: ADR-0005 (telemetry removal), ADR-0003 (AI transport), ADR-0011 (MCP).
