# Drive Build — Waves 1–2 Completion Report

*Run of the `drive-build` workflow (Waves 1–2 + checkpoint). Build environment was **degraded**: the Metal shader compiler is unavailable on this machine (Command Line Tools only, no Xcode.app), so any crate that transitively compiles `warpui` cannot be built. Verification was therefore per-crate (`cargo check -p` / `cargo test -p` on warpui-free crates) plus the standing zero-egress audit; the GUI/integration build is **deferred**, not failed.*

## Verdict

| Phase | State | Gate |
|-------|-------|------|
| Wave 0 — fork & rebrand | done | `drive/fork-rebrand` (commit `ed89d7a`) |
| Wave 1 — the strip (offline, zero-egress) | **complete & merged** | `drive/wave1` — PASS (degraded) |
| Wave 2 — native BYOK AI + secrets | **complete & merged** | `drive/wave2` — PASS (degraded), independently verified |
| Waves 3–5 | not started | out of this workflow's scope |

The standing **zero-egress audit (ADR-0002) is green** at the Wave 2 tip: 5/5 in `crates/http_client/tests/zero_egress.rs`.

## Wave 1 — offline, zero-egress (4 parallel tracks)

All four strip tracks landed on `drive/wave1`, each as its own merge commit, each carrying the egress-audit module additively.

| Track | ADR | Review loop | Outcome |
|-------|-----|-------------|---------|
| 1.1 telemetry & crash | 0005 | rounds 1→gate: neutralized egress paths, removed dead `http_client` field | merged |
| 1.2 auth → local user | 0004 | rounds 1→3: cut `warp_graphql`/`managed_secrets`/`cynic` from auth dep graph, ported egress enforcement | merged |
| 1.3 cloud sync & Drive | 0006 | rounds 1→5: removed sync transport, kept local cloud-object CRUD, closed open issues as correctly deferred | merged |
| 1.4 other phone-home | 0002 | rounds 1→4: removed autoupdate/experiments/`remote_server`/RTC, added non-vacuous egress audit gate | merged |

**Wave 1 gate (P0):** terminal builds the warpui-free crates clean offline, AI temporarily disabled, audit test green. PASS (degraded).

## Wave 2 — native BYOK AI + secrets

Three branches, each cut from the Wave 1 integration tip and run through the full per-track pipeline (doc-gate → TDD impl → review-grade-fix loop → egress audit → validate-and-fix), then merged into `drive/wave2`.

| Track | ADR | Review loop | Outcome |
|-------|-----|-------------|---------|
| 2.1 LocalAIClient + 2.3 streaming/tool-loop (spine) | 0003 | ~27 commits; 2.1 to round 3 (BYOK credential forwarding + redaction, dual-cfg async_trait), 2.3 to round 2 (CWE mid-loop, shell proto, test hardening) | merged |
| 2.2 provider adapters (OpenAI / Anthropic / Google / OpenAI-compat) | 0003, 0008 | ~27 commits; round 2 defects closed, adapters moved into `crates/ai` per SPEC §5.2, egress chokepoint enforced | merged |
| 2.5 secrets vault | PRD §6.6, ADR-0015 | ~26 commits; round 1 defects + improvements, zeroize plaintext on flush, scrubbed `warp_managed_secrets`, validate-and-fix confirmed per-crate-green | merged |

### Integration conflict (the hard part)

Spine and providers had **independently created `crates/ai/src/local_backend/mod.rs` as two different abstraction layers** — they were designed to compose but never met on a shared branch:

- **Spine** built the top-level injection seam: `LocalProviderBackend` trait, `LocalMultiAgentBackend` struct, `RequestParams` — the types `tool_loop.rs` and `app/src/ai/agent/api/local_impl.rs` call into.
- **Providers** built the concrete adapter layer: `ProviderAdapter` trait, `ProviderConfig`/`ProviderMessage`/`MessageRole`, helper fns, and per-provider submodules (`anthropic`/`openai`/`google`/`openai_compat`/`error`/`mock`).
- Both defined their own `ProviderStream`, which clashed on merge.

**Resolution (per SPEC §5.2 / ADR-0003):** kept spine's `LocalProviderBackend`/`LocalMultiAgentBackend` as the top seam, placed providers' `ProviderAdapter` + submodules underneath as the concrete impls, and unified `ProviderStream` to one type — `Pin<Box<dyn Stream<Item = Result<ResponseEvent, ProviderError>> + Send + 'static>>` (with the standard WASM-conditional non-`Send` variant). `tool_loop.rs` needed one `Err(e) -> Err(e.into())` adaptation since its channel carries `anyhow::Error` and `ProviderError: Into<anyhow::Error>`. Files touched: `local_backend/mod.rs`, `lib.rs`, `tool_loop.rs`, `Cargo.toml`.

### Wave 2 gate (P1) — PASS (degraded), independently verified

| Check | Command | Result |
|-------|---------|--------|
| working tree clean on `drive/wave2` | `git status` | clean, 0 unmerged |
| no leftover conflict markers | `grep -rn '<<<<<<<\|>>>>>>>' crates/ai/src/` | none |
| single canonical `ProviderError` | `grep -rn 'enum/struct ProviderError'` | one, in `error.rs` |
| `ProviderStream` deduped | `grep -rn 'type ProviderStream'` | one per `#[cfg]` target, same file |
| ai crate compiles | `cargo check -p ai` / `--all-features` | green |
| ai tests compile | `cargo test -p ai --no-run` | green |
| zero-egress audit | `cargo test -p http_client --test zero_egress` | **5 passed** |

A read-only adversarial verifier re-ran all of the above independently and returned **PASS**.

**Deferred (metal-blocked, unverifiable on this machine):** full workspace `cargo build`, the `app`/`warp` GUI crate, and any integration run that links `warpui`. `app/src/ai/agent/api/local_impl.rs` (the caller of the unified seam) was read and confirmed consistent but not compiled.

## Outstanding before Wave 3

- **Three parked grills need proposed resolutions:** 0009 (CLI integration depth), 0010 (agent-assets semantics), 0011 (MCP host: elicitation/roots). ADR-0015 (secrets-vault backend) is also `Needs-grill` on the Linux-fallback thread, pending user sign-off. *(Update 2026-06-09: all four resolved — 0009/0010/0011 drafted and Accepted; 0015 Accepted with the Linux audit deferred to the Linux wave.)*
- **Waves 3–5** (MCP + multi-agent hosting, budgets/metering, full local parity) were beyond this workflow's scope.

## Disk note

The run's seven isolated build worktrees filled the data volume to 99% (the same failure recorded in the `parallel-worktree-builds-fill-disk` memory). Recovered by deleting the per-worktree `target/` dirs (~47 GB, fully regenerable); all branches, commits, and source preserved. The worktrees themselves remain registered (`git worktree list`) and can be pruned once Wave 2 is confirmed landed.
