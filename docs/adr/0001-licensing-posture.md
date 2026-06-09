# ADR-0001: Licensing posture — fork-and-strip under AGPL-3.0

- **Status:** Accepted
- **Date:** 2026-06-08
- **Deciders:** project author

## Context

Warp's client is open source at `warpdotdev/warp` under **AGPL-3.0** (except `warpui` and `warpui_core`, which are **MIT**). We want a local-first, privacy-respecting derivative with all analytics / auth / sync / network removed except user-configured LLM + MCP traffic. Two routes can produce it: modify Warp's source directly (**fork**), or reimplement from a behavioral spec without copying source (**clean-room**). Stated motivation is **privacy + learning**, explicitly *not* commercialization or relicensing.

## Technical context

Grounded in the source investigation (see `architecture-map.md`):

- **The licensing split is confirmed in-repo:** `LICENSE-AGPL` + `LICENSE-MIT`; `README.md` states only `warpui` and `warpui_core` are MIT, all other crates AGPL-3.0. The terminal, AI, and persistence crates are therefore AGPL.
- **The removable cluster is seam-isolated:** of ~72 workspace crates, ~20 (`firebase`, `warp_server_auth`, `warp_server_client`, `graphql`, `cloud_object_*`, `remote_server`, `http_client`, …) carry the auth/sync/telemetry/network surface. Nearly every init hook is centralized in `app/src/lib.rs` → `initialize_app`; all server traffic funnels through one `ServerApiProvider` (`lib.rs:~1155`); AI is injected as `Arc<dyn AIClient>` (`lib.rs:1162`). A fork cuts at these points rather than untangling pervasive coupling.
- **A precedent build exists:** the `warp-oss` channel already disables telemetry, crash-reporting, and autoupdate in its `ChannelState`.
- **The clean-room wall is already breached for us:** producing the architecture maps required deep-reading the AGPL source, so we cannot serve as a clean-room implementer for any of it.

## Decision drivers

- Time to a working tool (weeks vs. months/years).
- Legal defensibility and risk.
- Ability to track upstream improvements.
- Learning value.
- Whether the result must ever be closed-source (currently: no).

## Considered options

1. **Fork-and-strip (stay AGPL-3.0)** — modify Warp's source, cut subsystems at known seams.
2. **Clean-room reimplementation (escape AGPL)** — new code from a sanitized behavioral spec; legitimately reuse MIT `warpui`.
3. **Hybrid** — reuse MIT `warpui` + clean-room only the AGPL parts.

## Decision

**We will fork-and-strip under AGPL-3.0 and publish source. We will not pursue clean-room.**

Rationale: AGPL explicitly permits modification + redistribution, and nothing in it forces telemetry retention — we may remove whatever we want. The architecture maps show the removable cluster is cleanly **seam-isolated** (~20 of ~72 crates, gated mostly in `app/src/lib.rs:initialize_app`, all network behind `ServerApiProvider`), so a fork is weeks of seam-cutting, not months of reimplementation. A defensible clean-room is impossible for us regardless: we have already read the AGPL source to build the maps, which breaches the clean-room wall. Clean-room's only unique benefit — escaping AGPL to relicense or close the source — is explicitly out of scope.

## Consequences

- **Positive:** fast path to a working tool; zero derivation risk (AGPL-sanctioned); can rebase on upstream Warp to inherit improvements; deep learning from a real, sophisticated codebase.
- **Negative / cost:** the result is **permanently AGPL** (cannot be relicensed or closed); on distribution we must publish complete corresponding source and preserve license/copyright notices; ongoing cost to re-strip any telemetry upstream re-introduces.
- **Neutral / follow-ups:** drop Warp trademarks/branding (rename to "Drive"); AGPL §13 (network) obligations are inert for a purely local app once `remote_server` is removed; revisit this ADR only if a closed-source product is ever desired.

## References

- `architecture-map.md` — core / auth / telemetry / AI maps (network map pending).
- Source: `LICENSE-AGPL`, `LICENSE-MIT`, `README.md` (Licensing section), `app/src/lib.rs` (`initialize_app`), `crates/` workspace manifest.
- GNU AGPL-3.0 — §5–§6 (conveying corresponding source on distribution), §13 (remote network interaction); the GNU AGPL license FAQ.
- Related: ADR-0002 (zero-egress invariant), ADR-0003 (AI transport), ADR-0007 (platform), ADR-0012 (parity / definition of done).
