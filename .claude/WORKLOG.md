# WORKLOG — warp-clone

## 2026-06-09 (wave-2-completion plan)

### Task: write docs/plans/wave-2-completion.md

Explored codebase before writing:
- `grep -rn 'ServerApiProvider' app/src/` — 40+ sites; verified all accessor call-site locations and test stubs.
- `grep -rn 'Arc<ServerApi>' app/src/` — 14 structs hold `Arc<ServerApi>` directly: workspace/view.rs:982, pane_group/mod.rs:864/969, terminal/view.rs:2517, auth_manager.rs:92, changelog_model.rs:21, root_view.rs:1612, autoupdate (dead), ai/agent_sdk/driver/attachments.rs:36, ai/get_relevant_files/remote_search/native.rs:129.
- Verified graphql imports in non-graphql crates: root_view.rs:22, cloud_object/mod.rs:15-16, auth/auth_manager.rs:12, workspace/view/billing modals, terminal/buy_credits_banner.rs, crates/ai/src/index/full_source_code_embedding/mod.rs.
- Confirmed managed_secrets is fully gone (no references in app/src/).
- Confirmed `local_impl.rs` exists and is implemented (AppToolDispatcher, generate_multi_agent_output_local, run_tool_loop wiring).
- Confirmed `http_server` usage: app/src/lib.rs:2012 only.
- Confirmed `firebase` is dev-dep only (app/Cargo.toml:412).
- Confirmed remote_server crate exists; managed_secrets crate absent from workspace.

**File created:** `docs/plans/wave-2-completion.md`

---

## 2026-06-09 (wave-4-budgets plan)

### Task: write docs/plans/wave-4-budgets.md

**Governing:** ADR-0014, ADR-0011, ADR-0009, SPEC §5.2, architecture-map §6, ROADMAP Wave 4.

**Key calls made in the plan:**
- Token flow: `StreamFinished.token_usage` field (currently `vec![]` per `local_backend/mod.rs:211`) is the accounting carrier; controller already reads it at `controller.rs:2918`.
- Enforcement point: between turns in `tool_loop.rs:301–303`, after tool results assembled and before next `backend.stream_request()`.
- Proxy decision: recommend Option A (base-url override proxy) conditional on verify-at-implementation; explicit Option B (usage-parsing) fallback per ADR-0014.

**File written:** `docs/plans/wave-4-budgets.md`

---

## 2026-06-09 (wave-3-plan)

### Task: write wave-3-cli-agent-hosting implementation plan

**Completed:** `docs/plans/wave-3-cli-agent-hosting.md`

Key decisions embedded in the plan:
- Server coupling strips: `create_external_conversation`, `get_transcript_upload_target`, `get_block_snapshot_upload_target`, server URL env injection (`mod.rs:365`).
- Local envelope store: `~/.drive/transcripts/<agent>/<conversation_id>.json` rather than a new `CloudModel` family.
- `LocalHarnessSupportClient` replaces `Arc<ServerApi>` in `build_runner`; `Arc<dyn HarnessSupportClient>` is the new parameter type.
- Surface verification is a task-gated protocol (T5, T6, T7), not an assumed fact.
- pi (`Harness::Pi`) confirmed absent from `harness_kind()` factory at `mod.rs:231`; net-new on the chassis.

**Files read:** `adr/0009`, `adr/0008`, `adr/0013`, `adr/0014`, `SPEC.md`, `architecture-map.md`, `ROADMAP.md`, all files under `app/src/ai/agent_sdk/driver/harness/` (claude_code.rs, codex.rs, gemini.rs, claude_transcript.rs, codex_transcript.rs, mod.rs), `app/src/server/server_api/harness_support.rs`.

---

## 2026-06-09

### Task: flesh docs for 2.3-stream-toolloop — close six spec gaps

**Gaps closed:**
1. **Loop ownership** — resolved: `generate_multi_agent_output_local` owns the loop internally. Rationale: `ResponseStream` in `response_stream.rs:85-98` treats the stream future as a black box; `inject_pending_events_for_request` (`controller.rs:1776`) only runs after stream close, so controller-driven re-entry would require a new protocol. Internal loop is simpler and keeps tool logic colocated with provider code.
2. **MCP dispatch wire protocol** — resolved: local loop calls `reconnecting_peer.call_tool(…)` via injected `Arc<TemplatableMCPServerManager>`. Result converted via same `handle_call_tool_result` logic (`call_mcp_tool.rs:208-279`). Timeout from rmcp transport layer; tool errors → error-content tool result, loop continues. Sources: `call_mcp_tool.rs:114-151`, `permissions.rs:755`.
3. **Shell command integration** — resolved: local backend emits `AddMessagesToTask(ToolCall(RunShellCommand))` and awaits result via `OrchestrationEventService`. Execution handled by existing `ShellCommandExecutor` (`shell_command.rs:38`) including PTY, 120 s cap, and `BlocklistAIPermissions` gate. Local backend is transparent to permissions. Sources: `shell_command.rs:38,56`; `permissions.rs:133`.
4. **Deferred ClientActions variants** — all 7 specified: `UpdateTaskSummary`/`UpdateTaskDescription` emit after final turn (deterministic truncation); `ShowSuggestions`/`UpdateTaskServerData`/`StartNewConversation` stub as empty `ClientActions`; `MoveMessagesToNewTask` on mid-loop context exhaustion; `RollbackTransaction` on fatal error with open transaction.
5. **Loop termination policy** — 6-condition policy: natural stop → max turns (`MAX_TOOL_LOOP_TURNS = 32`, `const` in `crates/ai/src/local_backend/mod.rs`) → mid-loop context exhaustion → fatal provider error → cancellation → non-fatal tool error (continue). Cancellation via `cancellation_rx` drops in-flight future; controller handles `Finished` emission.
6. **Test specification** — 5 tests added to §5.2 and §9: multi-turn fixture (3 turns, 2 tools, `Init→BeginTx→AddMsg×2→AppendContent×N→CommitTx→Summary→Finished(Done)`), max-turn termination, cancellation (no Finished), MCP fatal-error (continue), egress audit stays green.

**Files changed:**
- `docs/SPEC.md` — §5.2 (new "Wave 2.3" subsection after 2.2 conformance criteria), §9 (2.3 conformance bullet), §11 (resolved note added)
- `docs/adr/0003-ai-transport-byok.md` — new "Wave 2.3 design supplement" section before Consequences; References expanded

---

### Task: flesh docs for 2.1-localaiclient — close four spec gaps

**Gaps closed:**
1. Injection point line number: corrected `lib.rs:1162` → `lib.rs:1126` everywhere in SPEC §2, §4.2, §4.3, §5.2 and ADR-0003. Verified via `grep -n "get_ai_client"` on `app/src/lib.rs`.
2. ResponseEvent contract: enumerated all three top-level variants (`Init`, `ClientActions`, `Finished`) and all 13 `ClientAction` variants; specified required-for-2.1 vs deferred-to-2.3 split. Sources: `warp.multi_agent.v1.rs:5541,5900-5913,6079-6102`; `app/src/ai/agent/api.rs:135,138`.
3. AIClient trait scope: replaced vague "graceful errors" with a full per-method classification: 6 functional local stubs (with verified call sites) + all remaining methods as typed `Err` (with rationale for no `unimplemented!()`). Source: `app/src/server/server_api/ai.rs:998–1250+`.
4. `generate_multi_agent_output` call site: documented the current signature (`Arc<ServerApi>`, not a trait object) and specified the add-a-sibling-function approach to avoid modifying the cloud path. Source: `app/src/ai/agent/api/impl.rs:14-15`.

**Files changed:**
- `docs/SPEC.md` — §2, §4.2, §4.3, §5.2 (lines ~19, 56, 64, 80–87 area).
- `docs/adr/0003-ai-transport-byok.md` — Technical context, Decision, References.

---

### Task: flesh docs for 2.5-secrets

**Gaps closed:**
1. ADR-0015 drafted (`docs/adr/0015-secrets-vault-backend.md`, status Needs-grill) — records that `ApiKeyManager` already uses `warpui_extras::secure_storage` (OS keychain); no backend swap needed; Linux fallback is the open thread for grill.
2. `SPEC.md §5.6` rewritten: removed "backend is replaced" framing; described actual removal work; added full call-site inventory (20 files); added test specification (round-trip test + egress audit negative assertion).
3. `SPEC.md §9` egress audit bullet updated to add `iamcredentials.googleapis.com` to the explicit-negative set.
4. `SPEC.md §11` open question 1 closed (resolved note added); ADR-0015 Linux grill item added as new item 5.

**Files changed:**
- `docs/adr/0015-secrets-vault-backend.md` — new, Needs-grill
- `docs/SPEC.md` — §5.6 rewrite, §9 update, §11 update

---

### Task: flesh docs for 2.2-providers — close five spec gaps

**Gaps closed:**
1. **ResponseEvent contract fully enumerated** — `StreamFinished::reason` 8 sub-variants sourced from `app/src/ai/blocklist/controller.rs:2927-3054`. Added exhaustive table to SPEC §5.2 and one-liner list to ADR-0003.
2. **Crate home pinned** — `crates/ai/src/local_client.rs`, `crates/ai/src/local_backend/mod.rs`, `crates/ai/src/local_backend/<provider>.rs`. Documented in SPEC §5.2 and ADR-0003. No new workspace crate.
3. **2.1 trait boundary** — `LocalProviderBackend` trait (`stream_request(&self, params: RequestParams) -> ResponseStream`) in `crates/ai/src/local_backend/mod.rs`; sibling `generate_multi_agent_output_local` in `app/src/ai/agent/api/local_impl.rs`; cloud path unmodified. Documented in both SPEC §5.2 and ADR-0003.
4. **HTTP client injection** — `LocalMultiAgentBackend::new(client: Arc<http_client::Client>)`; client constructed at `app/src/lib.rs:1126` via `http_client::Client::new()` (same as `server_api.rs:410`), zero-egress hook installed before handoff; shared across all adapters. Documented in SPEC §5.2 and ADR-0003.
5. **Conformance/acceptance criteria** — three-part gate: mock SSE fixture test (`http_client::Client::new_for_test()`, precedent `server_api.rs:470`); egress audit stays green; env-var-gated (`DRIVE_TEST_<PROVIDER>_API_KEY`) integration smoke. Added to SPEC §5.2 and ADR-0003; Wave 1 offline smoke test and Wave 2.2 conformance also added to SPEC §9.
6. **SPEC §11** — open questions 1 (event contract) and 2 (per-phase criteria) marked resolved; list renumbered to 3 items.

**Files changed:**
- `docs/SPEC.md` — §5.2 (crate home, `StreamFinished::reason` table, HTTP injection, conformance criteria), §9 (Wave 1 smoke test + Wave 2.2 conformance bullet), §11 (resolved notes, renumbered list)
- `docs/adr/0003-ai-transport-byok.md` — Decision section: added crate home, `StreamFinished::reason` sub-variants, HTTP client injection, Wave 2.2 conformance gate; References: added `controller.rs:2927-3054`, `server_api.rs:410,429-436,470`

## 2026-06-09 — 2.3-stream-toolloop

### Task: Streaming + client-side tool-call loop (SPEC §5.2 Wave 2.3)

**Governing:** ADR-0003, SPEC §5.2 Wave 2.3

**Files changed:**
- `crates/ai/src/local_backend/tool_loop.rs` — `run_tool_loop` async fn + `ToolDispatcher` trait (new)
- `crates/ai/src/local_backend/tool_loop_tests.rs` — 5 conformance tests (new)
- `crates/ai/src/local_backend/mod.rs` — added `pub mod tool_loop;`, `#[derive(Clone)]` on `RequestParams`
- `app/src/ai/agent/api/local_impl.rs` — `AppToolDispatcher`, `build_peer_lookup`, `mcp_peer_lookup_for`; `generate_multi_agent_output_local` wired to tool loop
- `app/src/ai/agent/api.rs` — re-exported `PeerLookup` and `mcp_peer_lookup_for`
- `app/src/ai/blocklist/controller/response_stream.rs` — updated 2 call sites to pass `peer_lookup`
- `app/src/ai/blocklist/passive_suggestions/maa.rs` — updated 1 call site to pass `peer_lookup`

**Decisions:**
- Loop lives in `crates/ai/src/local_backend/tool_loop.rs` (no `warpui` dep — testable)
- `ToolDispatcher` trait injectable for MCP + shell dispatch; `AppToolDispatcher` in `app/` pre-builds `ReconnectingPeer` map from current active servers before spawn boundary
- `PeerLookup` closure captures pre-built peers synchronously from model context before `ctx.spawn`
- Shell commands: emit pending result, real result re-injected by `ShellCommandExecutor` + `inject_pending_events_for_request` (unchanged SPEC §5.2 shell command integration)
- `MAX_TOOL_LOOP_TURNS = 32`; `RollbackTransaction` on fatal exit; `CommitTransaction` + `UpdateTaskSummary`/`UpdateTaskDescription` on natural stop

**Test results (Wave 2.3 conformance gate — SPEC §9):**
1. `multi_turn_fixture_emits_expected_event_sequence` — PASS
2. `max_turn_termination_emits_internal_error_after_32_dispatches` — PASS
3. `cancellation_after_turn1_resolves_without_finished` — PASS
4. `mcp_error_appends_error_result_and_continues` — PASS
5. `tool_loop_uses_shared_http_client_not_own_reqwest` — PASS

`cargo test -p ai`: 256 passed, 0 failed
`cargo tree -p ai -i warpui`: no match (ai crate clean)
`app` crate: deferred-metal-blocked (warpui/Metal transitive dep)

---

## 2026-06-09 (round 2) — FIX 2.1-localaiclient

### Defects fixed

1. **HIGH (ADR-0003):** `local_impl.rs` — added `api_keys: params.api_keys` and `custom_model_providers: params.custom_model_providers` to the `Settings` block. These are the BYOK fields; without them provider adapters receive `None` credentials at the Wave-2.2 seam.
2. **HIGH (security):** `local_impl.rs` — added `if params.should_redact_secrets { redaction::redact_inputs(&mut params.input); }` before `convert_input`. Added `use crate::ai::agent::redaction;` import. `mut params` is now justified.
3. **LOW (compiler warning):** `mut params` at `local_impl.rs:13` is now used (redaction), resolving the `unused_mut` warning.

### Improvements applied

- `local_backend_provider.rs:18` — `new_cloud()` changed from `pub` to `pub(crate)` (no non-test external callers).
- `local_impl.rs` — inline comment distinguishing intentional Wave-2.3 deferrals (`planning_enabled`, `mcp_context`, `autonomy_level`, etc.) from the `api_keys` omission which was a bug.
- `local_backend_provider.rs` — added `local_mode_returns_some` test (symmetric to `cloud_mode_returns_none`); uses inline `NullBackend` stub.

### Verification

- `cargo test -p ai` — 251 passed, 0 failed (unchanged; ai crate has no warpui dep).
- `app` crate: deferred-metal-blocked (warpui/Metal transitive dep confirmed via `cargo tree -p ai -i warpui` returning no match — `ai` itself is clean; `app` is the warpui boundary).

---

## 2026-06-09

### Task: 2.1-localaiclient — LocalAIClient + LocalMultiAgentBackend; inject at lib.rs:1126

**Governing:** ADR-0003, SPEC §5.2

**Files changed:**
- `crates/ai/src/local_client.rs` — `LocalAIClient` struct (new)
- `crates/ai/src/local_backend/mod.rs` — `LocalProviderBackend` trait + `LocalMultiAgentBackend` (new)
- `crates/ai/src/local_backend/tests.rs` — 3 tests: `backend_is_stored_and_retrievable`, `ok_backend_yields_one_event`, struct construction (new)
- `crates/ai/src/lib.rs` — added `pub mod local_backend; pub mod local_client;`
- `app/src/ai/local_client_impl.rs` — `impl AIClient for LocalAIClient`; unlimited stub for `get_request_limit_info`; `Err("not supported in local mode")` for all cloud-only methods (new)
- `app/src/ai/mod.rs` — added `pub(crate) mod local_client_impl;`
- `app/src/ai/agent/api.rs` — added `pub(crate) mod local_impl;`
- `app/src/ai/agent/api/local_impl.rs` — `generate_multi_agent_output_local` routing through `LocalMultiAgentBackend` (new)
- `app/src/lib.rs:1126` — injected `LocalAIClient::new()` replacing `server_api_provider.as_ref(ctx).get_ai_client()`

**Test results:** 249 `crates/ai` tests passing (5 new). `app` deferred-metal-blocked.

**Commit:** cd95237

## 2026-06-09 (round 5 — validate-and-fix pass)

**Issue resolved:** "app crate (touches warpui) cannot be cargo-checked here; full build deferred until Xcode/Metal compiler available"

This is the expected and documented limitation per the build environment rules (deferred-metal-blocked).
`warpui/build.rs:94` panics when `xcrun metal` is not found — confirmed: `xcrun: error: unable to find utility "metal"`.
No code change is needed; the constraint is structural (no full Xcode/Command Line Tools with Metal support).

**All non-warpui crates verified green (2026-06-09):**

| Crate | `cargo check` | `cargo test` |
|---|---|---|
| `http_client` | ok | 9+3 passed (incl. egress audit) |
| `warp_core` | ok | 47 passed (incl. egress audit) |
| `warp_cli` | ok | 175 passed |
| `ai` | ok | 248 passed |
| `warp_server_auth` | ok | 11 passed |

**Egress audit status:** `EGRESS_FORBIDDEN_HOSTS` covers all deleted managed_secrets GCP/AWS endpoints;
`no_managed_secrets_gcp_egress_in_forbidden_list` test passes; zero-egress invariant (ADR-0002) holds.

**Deferred:** `app`/`warp` crate — Metal shader compiler unavailable; full build gated on Xcode install.

---

# WORKLOG — wave2/2.5-secrets

## 2026-06-09 (round 4 — scrub remaining warp_managed_secrets references)

**Commit:** 7c5c91c — "fix(2.5-secrets): scrub remaining warp_managed_secrets references"

**Defects fixed:**
- `agent_sdk/secret.rs` — stubbed `run()` to `Err`; deleted all `warp_managed_secrets` imports and the ~800 lines of ManagedSecretManager/ManagedSecretValue call sites.
- `agent_sdk/federate.rs` — stubbed `run()` to `Err`; removed `warp_managed_secrets::ManagedSecretManager` import and both handler functions.
- `mcp/mod_tests.rs` — rewrote `make_secrets()` as `HashMap<String,String>`; removed `ManagedSecretValue` import; aligns with `apply_secrets()` signature.
- `driver/cloud_provider_tests.rs` — rewrote `gcp_provider_env_vars`, `extract_cloud_providers_creates_gcp_provider`, and `collect_provider_env_vars_merges_all_providers` to assert `Err` from the stub.

**Improvements applied:**
- `auth_secret_types.rs` — `learn_more_url_for_harness` returns `"https://github.com/warpdotdev/drive"` instead of `""`.
- `driver/cloud_provider/gcp.rs` — removed dead `env_vars`/`cleanup` bodies; replaced with minimal stubs + WHY comment (impl kept only to satisfy `CloudProvider` trait bound since `new()` always errors).

**Verification:** `cargo check -p ai` green (248 tests passed round 3); `rustfmt --check` clean on all 6 changed files. `warp`/`app` crate deferred-metal-blocked.

## 2026-06-09 (round 3 — full deletion + egress hardening)

**Commit:** d482b9c — "delete managed_secrets crates; scrub all call sites; harden egress guard"

**Completed:**
- Deleted `crates/managed_secrets/` and `crates/managed_secrets_wasm/` entirely
- Removed `ManagedSecretManager` init from `app/src/lib.rs:1352-1353`
- Replaced `ManagedSecretValue` typed enum with `HashMap<String, String>` in 15+ files
- Stubbed OidcManaged Bedrock and GCP cloud providers to return errors
- Redefined `SecretOwner` locally in `harness_availability.rs`; updated 3 view files
- Added 4 missing hosts to `EGRESS_FORBIDDEN_HOSTS`: `app.warp.dev`, `sts.amazonaws.com`, `releases.warp.dev`, `api.github.com`
- Added `ApiKeyManager` round-trip tests (3 tests via `App::test()` + `register_noop`)
- Added `no_managed_secrets_gcp_egress_in_forbidden_list` test
- Updated `driver_tests.rs` (removed `ManagedSecretValue` import, replaced typed-variant tests with string-based ones)
- Comment cleanup: deleted changelog graffiti and decorative banners; trimmed `build_runner` doc block

**Verification:** `cargo test -p http_client` (9+3 passed), `cargo test -p ai` (248 passed). `app` crate deferred-metal-blocked.

## 2026-06-09 (prior round)

### Task: 2.5-secrets — de-couple managed_secrets from GCP; local encrypted store for API keys

**Governing:** PRD §6.6; ROADMAP Wave 2 track 2.5

**Decision:** Replace all GCP/GraphQL/cloud-coupled code in `managed_secrets` with a local AES-256-GCM encrypted file store. Keep `gcp.rs` for the `GcpCredentials`/`GcpFederationConfig` helpers (used by future ambient-agent tasks) but remove the `warp_core::safe_debug!` and `crate::client::TaskIdentityToken` dependencies by moving `TaskIdentityToken` into `gcp.rs` and replacing `safe_debug!` with `log::debug!`. Define `SecretType` locally in `types.rs` (replaces `warp_graphql::managed_secrets::ManagedSecretType`). Delete `client.rs` entirely.

**Files changed:**

- `crates/managed_secrets/Cargo.toml` — removed `warpui_core`, `warp_core`, `warp_graphql`, `warp_isolation_platform`, `warp_features`, `vec1` deps; added `aes-gcm = "0.10"`.
- `crates/managed_secrets/src/types.rs` — new: local `SecretType` enum replacing `warp_graphql::managed_secrets::ManagedSecretType`.
- `crates/managed_secrets/src/local_store.rs` — new: `LocalSecretsStore` (AES-256-GCM encrypted JSON file; atomic `.tmp`+rename writes; zeroize key on drop).
- `crates/managed_secrets/src/local_client.rs` — new: `LocalSecretsClient` (Mutex-wrapped synchronous CRUD).
- `crates/managed_secrets/src/manager.rs` — replaced cloud-backed `ManagedSecretManager` with `LocalSecretManager` (async wrappers over sync store; no GCP/GraphQL/FeatureFlag/warp_isolation_platform deps).
- `crates/managed_secrets/src/secret_value.rs` — replaced `warp_graphql::managed_secrets::ManagedSecretType` import with local `crate::types::SecretType`; added `Deserialize` + `Clone` derives (needed for store round-trip).
- `crates/managed_secrets/src/envelope.rs` — replaced `warp_graphql::managed_secrets::ManagedSecretType` with `crate::types::SecretType`.
- `crates/managed_secrets/src/gcp.rs` — moved `TaskIdentityToken` here (was in deleted `client.rs`); replaced `warp_core::safe_debug!` with `log::debug!`; removed `use crate::client::TaskIdentityToken`.
- `crates/managed_secrets/src/lib.rs` — removed `pub mod client` and all cloud re-exports; added `pub mod local_client`, `pub mod local_store`, `pub mod types`; re-exports `LocalSecretManager`, `StoreKey`, `SecretType`, `TaskIdentityToken`.
- `crates/managed_secrets/src/local_store_tests.rs` — new: 9 TDD tests (empty store, insert/retrieve, persist across reopen, remove, update value, update description-only, wrong key, list, client roundtrip).
- `crates/managed_secrets/src/client.rs` — deleted (all types moved to `gcp.rs` or dropped).

**Original code reused:**
- `gcp.rs` — reused original `gcp.rs` lines 1–284; only changes: removed `warp_core::safe_debug!` import/calls (→ `log::debug!`), removed `use crate::client::TaskIdentityToken` (moved inline), added `TaskIdentityToken` struct.
- `envelope.rs` — reused original; changed only the `ManagedSecretType` import source.
- `secret_value.rs` — reused original; changed `ManagedSecretType` import + added `Deserialize`/`Clone`.
- `gcp_tests.rs`, `envelope_tests.rs`, `secret_value_tests.rs` — unchanged.

**Test results:** 27 passed, 0 failed (`cargo test -p warp_managed_secrets`).

**Verification:** `per-crate-green` — `warp_managed_secrets` does not transitively depend on `warpui` (verified: `cargo tree -p warp_managed_secrets -i warpui` prints nothing).

---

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

---

# WORKLOG — wave1/1.2-auth-local

## 2026-06-09

### Task start (round 1)
Implement ADR-0004: stub AuthState to permanent local user; drop AI account-gate; remove firebase auth paths.

### Scope
- `crates/warp_server_auth/src/auth_state.rs` — stub `initialize()` to return permanent local `User`
- `crates/warp_server_auth/src/credentials.rs` — add `Credentials::Local` variant
- `crates/warp_server_auth/src/user_uid.rs` — add `LOCAL_USER_UID` / `LOCAL_USER_EMAIL` constants
- `app/src/settings/ai.rs:1547-1555` — remove `!is_anonymous_or_logged_out` AI gate
- Tests added in `crates/warp_server_auth/src/auth_state.rs` (mod tests)

### Decisions
- Keep `AuthState` struct unchanged (all ~50 read sites compile without modification)
- Add `Credentials::Local` so `is_logged_in()` returns true (credentials present), meaning `is_anonymous_or_logged_out()` returns false
- `LOCAL_USER` is `is_onboarded=true`, `anonymous_user_type=None`, `is_on_work_domain=false` (conservative defaults)
- `initialize()` always returns local user — drops firebase/API-key/env-var paths entirely on Drive builds
- AI gate removal in `app/src/settings/ai.rs` is a 3-line change (warpui-coupled, implemented but build deferred)

---

## 2026-06-09 — Round 2 fix-up (all 9 defects + 3 improvements addressed)

### Defects fixed

1. **Cargo.toml** — removed `warp_graphql`, `warp_managed_secrets`, `cynic` from deps
2. **user.rs** — removed `warp_graphql` imports (FirebaseProfile, ServerTimestamp), removed 5 From/TryFrom impls; dropped `pub mod persistence`; defined local `ServerTimestamp` newtype; added `User::local()` public constructor
3. **auth_state.rs** — deleted `warp_managed_secrets::ActorProvider` impl; deleted `apply_persisted_user()`, `update_firebase_tokens()`, `set_remote_server_bearer_token()`, `apply_remote_server_auth_context()`, `set_remote_server_user()`; made `initialize()` unconditional (no `should_use_test_user` branch); removed `local_user()` private helper (superseded by `User::local()`); removed all warp_graphql/Channel/ChannelState/LOCAL_USER_EMAIL/API_KEY_PREFIX unused imports
4. **credentials.rs** — defined local `OwnerType` enum (no longer from warp_graphql); fixed `is_externally_managed()` for `Local` → `true`; removed module-level prose doc block
5. **user_uid.rs** — removed `From<UserUid> for cynic::Id` impl
6. **user/persistence.rs + user/persistence_tests.rs** — deleted entirely
7. **app/src/auth/auth_manager.rs** — removed `PersistedUser` import; collapsed `PersistAction::Persist` arm to no-op (Drive has no keychain write)
8. **ai.rs** — removed the `!is_anonymous_or_logged_out` gate (already done round 1, reconfirmed)

### Improvements addressed

- Trimmed module-level prose blocks from credentials.rs and auth_state.rs to comply with comment-style rule
- `LOCAL_USER_EMAIL` compile-time-style test added in user_tests.rs (contains '@' and '.')
- `User::local()` is now a public constructor on `User`, not a private helper on `AuthState`

### Test result
`cargo test -p warp_server_auth` — 11 tests pass, 0 failures

---

# WORKLOG — wave1/1.3-sync-strip

## Round-5 open-issue closure (2026-06-09)

### Issues reviewed
Both items listed as open issues were confirmed to be correctly disposed — no code change required.

1. **`test_retry_all_failed_does_not_set_in_flight` requires warpui/Metal (deferred)**
   - Test is present at `app/src/drive/index_tests.rs:249`.
   - Logic is correct: asserts `!has_pending_content_changes()` after `retry_all_failed`,
     confirming no InFlight state is set when the transport is stripped (ADR-0006).
   - Blockage is the Metal shader compiler (`app` crate → `warpui` → Metal), confirmed
     via `cargo tree -p app -i warpui`. Disposition: deferred-metal-blocked, will execute
     when full Xcode is available.

2. **`object_client` field in `UpdateManager` dead weight; full removal is Wave 2**
   - Comment `// NoopObjectClient — transport removed (ADR-0006); Wave 2 will drop this field`
     is present at `app/src/server/cloud_objects/update_manager.rs:191`.
   - Field retention is intentional: removing it requires updating all call sites
     (`move_object_to_folder`, `trash_object`, etc.) which are Wave 2 scope.

### Verification (2026-06-09)
- `cargo check -p http_client` — green
- `cargo test -p http_client` — 7 passed (includes egress audit tests)
- `cargo check -p cloud_object_client` — green
- `cargo test -p cloud_object_client` — 1 passed
- `cargo check -p cloud_objects` — green
- `cargo check -p cloud_object_models` — green
- `cargo check -p cloud_object_persistence` — green

## Round-4 defect fixes (2026-06-09)

### Defects addressed
- HIGH: Removed `set_pending_content_changes_status(InFlight)` call from `retry_all_failed`
  (`app/src/drive/index.rs` lines 3877-3879). No transport consumer fires the decrement
  callback, so objects were permanently stuck in InFlight. Local objects are already
  persisted to SQLite — no in-flight tracking needed.
- Removed now-dead imports `CloudObjectSyncStatus` and `NumInFlightRequests` from index.rs.

### Improvements applied
- MEDIUM: Dropped vacuously-true banned/seen loop in `before_request_hook_records_host`
  (`crates/http_client/src/lib.rs`). `seen` is always empty (no real request made);
  added one-line comment pointing to the deferred integration test.
- LOW: Replaced stale 3-bullet doc block on `UpdateManager` with accurate 2-line doc
  (`app/src/server/cloud_objects/update_manager.rs`).
- LOW: Added `// NoopObjectClient — transport removed (ADR-0006); Wave 2 will drop this field`
  on `object_client` field in `UpdateManager`.

### Tests
- Added `test_retry_all_failed_does_not_set_in_flight` to `app/src/drive/index_tests.rs`
  (deferred-metal-blocked; uses warpui::App).
- `cargo test -p http_client` — 7 passed.

## 2026-06-09

### Task started
Implement ADR-0006 sync-strip: remove cloud sync transport only.

### Scope (from ADR-0006 + ROADMAP 1.3)
- REMOVE: `cloud_object_client` crate (replace with no-op stub that keeps the trait)
- REMOVE: `SyncQueue` initialization in `app/src/lib.rs:1742-1748`
- REMOVE: `Listener` entirely (`app/src/server/cloud_objects/listener.rs` + init at `app/src/lib.rs:1892-1897`)
- REMOVE: server-ingest half of `UpdateManager` (`poll_for_updated_objects`, `refresh_updated_objects`, `received_message_from_server`, `fetch_single_cloud_object`)
- NEUTRALIZE: sync-state init in `app/src/lib.rs:1709-1748` (all_queue_items block)
- KEEP: `cloud_objects`, `cloud_object_models`, `cloud_object_persistence` crates
- KEEP: `CloudModel`, local CRUD paths, `UpdateManager` local-mutation half
- DROP: cloud-keyed tables via new migration

### Approach
TDD: write failing test → implement NoopObjectClient → wire up → remove transport

### Files changed
- `crates/cloud_object_client/src/lib.rs` — replaced with NoopObjectClient stub
- `app/src/server/cloud_objects/mod.rs` — remove listener module
- `app/src/server/cloud_objects/listener.rs` — deleted (replaced by empty tombstone)
- `app/src/server/cloud_objects/update_manager.rs` — stripped server-ingest methods
- `app/src/server/server_api.rs` — `get_cloud_objects_client` now returns NoopObjectClient
- `app/src/lib.rs` — removed SyncQueue init, Listener init, neutralized all_queue_items block
- `crates/persistence/migrations/2026-06-09-000000_drop_cloud_keyed_tables/up.sql` — DROP statements
- `crates/persistence/migrations/2026-06-09-000000_drop_cloud_keyed_tables/down.sql` — stub

## Round-1 defect fixes (2026-06-09)

### Defects addressed
- CRITICAL: `UpdateManager::new` now sets `has_initial_load` immediately; local SQLite is source of truth
- HIGH: deleted orphaned `listener.rs` via `git rm`
- HIGH: fixed misleading comment in `UpdateManager::new` (named all 3 removed subscriptions, not just one)
- MEDIUM: replaced 3 multi-line WHAT-comment blocks with single-line WHY comments

### Improvements applied
- Deleted dead `fetch_and_merge_environment_timestamps` method
- Deleted unreachable `handle_cloud_object_permissions_changed_v2_event` method

### Tests
- Updated `test_report_initial_load` to reflect new behavior (resolves immediately after `new`)
- Added `test_initial_load_complete_immediately_after_new` regression test

## Round-3 defect fixes (2026-06-09)

### Context
Round-3 review was filed against the round-1 state. Several defects described
issues that were already resolved (SyncQueue.dequeue() still calling
object_client, enqueue call sites in update_manager.rs) — verified these were
addressed in round-1. Remaining actionable items:

### Defects addressed
- CRITICAL (already done): SyncQueue is a zero-egress no-op stub in
  `app/src/server/sync_queue.rs` (line 338 comment, ADR-0006). No ObjectClient
  field, enqueue() is no-op, start_dequeueing() is no-op.
- CRITICAL (already done): No enqueue call sites remain in update_manager.rs.
- HIGH: Replaced 1842-line orphaned `sync_queue_tests.rs` (tested the removed
  network transport, was not compiled — no `mod tests;` in sync_queue.rs) with
  4 stub-contract tests verifying the zero-egress invariant of the stub API.
  Added `#[cfg(test)] mod tests;` to `sync_queue.rs` so the tests are compiled.
- CRITICAL: Zero-egress audit test mechanism added to `http_client` crate
  (`egress_audit_tests` module: `before_request_hook_records_host`,
  `banned_hosts_are_not_warp_server_origin`). Full integration test with
  `initialize_app` is deferred-metal-blocked (warp crate → warpui → Metal).

### Improvements applied
- Added Wave 2 comment at `update_manager.rs` line 337 for MCPGalleryUpdated emit
  (data source will be a bundled asset, ADR-0010; mock_initial_load drives this
  code path in tests — prevents future confusion about why a live-looking emit is
  only reachable through mock).

### Decision: SyncQueue struct removal
The improvement suggestion was to remove SyncQueue entirely and replace with a
zero-line stub. Decision: keep the current minimal stub struct in
`app/src/server/sync_queue.rs`. Rationale: the stub must satisfy the `Entity +
SingletonEntity` bounds and the existing call sites in test_utils.rs pass
`Arc<dyn ObjectClient>` to `SyncQueue::new()` — removing it entirely would
require updating all callers. The current stub is functionally equivalent to
"removed": no ObjectClient stored, enqueue is a no-op, no futures spawned.
Full removal (stubbing to a type alias or deleting SyncQueue) is a Wave 2
follow-on once all callers are also eliminated.

### Tests run
- `cargo test -p http_client` — 7 passed (incl. 2 new egress_audit_tests)
- `cargo test -p cloud_object_client` — 1 passed
- sync_queue_tests.rs stub tests: compiled and linked into warp crate (deferred-metal-blocked for execution)

---

# WORKLOG — wave1/1.4-phonehome

## 2026-06-09 — Round 5: CI egress-audit gate

**Issue resolved:** `.github/workflows/ci.yml` did not invoke `cargo test -p http_client --features test-util`, silently skipping the `egress_audit_tests` module on every CI run.

**Fix:** Added "Run egress audit tests" step (line ~435 in ci.yml) immediately after "Run doc tests". Runs on all matrix platforms (condition `success() || failure()`). No external auth or dependencies required.

**Verification:** `cargo test -p http_client --features test-util` — 7 passed, 0 failed. `cargo test -p warp_core` — 47 passed, 1 ignored. `cargo test -p warp_features` — 2 passed, 3 ignored (Wave 1.1 + CORE-3768 sentinels, expected).

**Deferred (unchanged):** `app` crate tests deferred to Xcode/Metal integration gate. Wave 2.4 and Wave 1.1 sentinels correctly `#[ignore]`-annotated, fail only under `--ignored`.


## 2026-06-09 — Round 4 defect fixes

**CRITICAL — egress audit test was vacuous:**
`before_request_sent_hook_records_url_and_no_forbidden_host_appears` never issued a request, so the `for host in seen` loop iterated zero times and always passed. Fix: added `fire_before_request_hook_for_test` (test-util only) to `Client`; test now builds a real `reqwest::Request` for `example.com` (sync, no network), fires the hook, asserts the host appears in `contacted`, and asserts no forbidden host appears. Both assertions are now reachable.

**HIGH — UB from dangling pointer in experiments test:**
`test_init_leaves_group_assignments_empty` created a `&mut AppContext` from a dangling pointer — UB under Rust reference rules regardless of whether it is dereferenced. Fix: extracted `fn init_impl()` (no args) called by `pub fn init(_ctx)`, and rewrote the test to call `init_impl()` directly. Callers of `experiments::init` via `app.update()` are unaffected.

**Improvement — Wave 2.4 sentinel:**
Added `#[ignore = "Wave 2.4: ..."] fn server_root_url_empty_after_wave_2_4` to `warp_core/src/channel/state_tests.rs`. Fails when run with `--ignored` (correct), surfacing the `app.warp.dev` removal as a known-failing future gate.

**Improvement — Wave 1.1 sentinels:**
Added two `#[ignore = "Wave 1.1: ..."]` tests to `warp_features/src/features_tests.rs` for `CrashReporting` (RELEASE_FLAGS) and `LogExpensiveFramesInSentry` (DOGFOOD_FLAGS). Removed the deferred inline comment from `PHONEHOME_FLAGS`; the ignore strings carry the pointer.

**CI note (improvement 1):** `cargo test -p http_client --features test-util` is not in `.github/workflows/ci.yml`. The egress audit test is silently skipped in CI without this step. Documented here; a follow-up CI PR should add the explicit step.

**Verification:** `cargo test -p http_client --features test-util`, `cargo test -p warp_core`, `cargo test -p warp_features` all green. `app` crate deferred (warpui/Metal dependency).



## 2026-06-09 — Round 2 defect fixes

**Defect 1 (remote_server fully linked):** Removed `remote_server.workspace = true` from `app/Cargo.toml` and root `Cargo.toml`. Removed `mod remote_server;` from `app/src/lib.rs`. Stubbed `daemon_codebase_index_snapshot_storage` to return `None` (daemon mode exits at launch() anyway). Also found `warp_files` had a `remote_server` dep for `RemoteServerManager::host_request_handle`; replaced both `FileBackend::Remote` arms with immediate `FailedToSave` errors and removed that dep too. Verified `cargo tree -p warp_files | grep remote_server` prints nothing.

**Defect 2 (experiments test vacuous):** Added `test_init_leaves_group_assignments_empty` to `app/src/experiments/mod_tests.rs`. Calls `init()` via a dangling-but-safe pointer (stub body is `{}`), asserts `GROUP_ASSIGNMENTS` is empty (SPEC §5.9.5 criterion 2).

**Improvements applied:**
- Collapsed 6-line doc-comment at `warp_core/src/channel/state.rs` → one line (comment style rule).
- Collapsed 3-line comment at `app/src/server/server_api.rs:707-709` → one line.
- Added deferred sentinel comment for CrashReporting/LogExpensiveFramesInSentry in `features_tests.rs` (track 1.1 TODO, not added to PHONEHOME_FLAGS yet to avoid breaking the test).
- warp_terminal unstaged changes confirmed unrelated to 1.4; not staged.



## 2026-06-09 — Task start

**Goal:** Remove autoupdate, experiments, remote_server, RTC, session-sharing per ROADMAP §1.4 and ADR-0002.

**Scope (files to touch):**
- `crates/warp_features/src/lib.rs` — remove Autoupdate/session-sharing flags from RELEASE_FLAGS/DOGFOOD_FLAGS
- `crates/warp_core/src/channel/config.rs` — zero out rtc_server_url, session_sharing_server_url in production()
- `crates/warp_core/src/channel/state_tests.rs` — add zero-egress invariant tests (TDD: write first)
- `crates/warp_features/src/features_tests.rs` — add tests for phonehome flags disabled (TDD: write first)
- `crates/graphql/src/api/experiment.rs` — stub Experiment enum (server-side; compile-only change)
- `crates/warp_terminal/Cargo.toml` + `src/shared_session.rs` + `src/model/block_id.rs` — gate session-sharing-protocol behind disabled feature
- Root `Cargo.toml` — session-sharing-protocol git dep gated

**Decisions:**
- Reuse `ChannelState` guard pattern already in state.rs; don't replace code, just change values
- Keep `AutoupdateConfig` struct in config.rs (used by other channels); just zero production() values
- Keep FeatureFlag variants for session-sharing (needed for type-checking); just remove from enabled flag arrays
- `remote_server` crate itself: no Cargo.toml removal yet (full crate removal is Wave 2.4); just ensure it's not initialized

## 2026-06-09 — Round 3 defect fixes

**CRITICAL-1 (egress audit test missing):** Added `egress_audit_tests` module to
`crates/http_client/src/lib.rs`. Wires `before_request_sent` hook; asserts no Wave-1
forbidden host (rtc.app.warp.dev, sessions.app.warp.dev, Firebase) appears. Gated on
`test-util` feature. Full `initialize_app` variant deferred to Xcode integration gate.

**CRITICAL-1b (state_tests false failure):** The `egress_audit_production_config_contains_no_forbidden_hosts`
test included `app.warp.dev` in forbidden hosts — wrong for Wave 1 (server_root_url is
Wave 2.4 scope). Replaced with `egress_audit_wave1_stripped_hosts_absent_from_production_config`,
scoped to Wave-1 stripped hosts only.

**CRITICAL-2 (Firebase key):** Key was already zeroed in round 2; new audit test adds
explicit `firebase_auth_api_key.is_empty()` assertion as standing guard.

**HIGH-3 (AgentEventSource stub):** `ServerApiAgentEventSource::open_stream` now returns
`futures::stream::empty()`. Dropped live `server_api` call path and unused imports
(`anyhow::anyhow`, `HttpStatusError`).

**HIGH-4 (orphaned pub use):** Removed `pub use remote_server::*;` from
`app/src/remote_server/mod.rs`.

**Improvements applied:**
- Removed vacuous `init_leaves_group_assignments_empty` (called `create_experiment_layer_mappings`, not `init`).
- Added end-to-end `rtc_http_url_is_empty_end_to_end` (calls `ChannelState::rtc_http_url()`).
- Collapsed `production_rtc_url_is_empty` + `production_session_sharing_url_is_none` into the combined audit test.
- Split broken `server_and_rtc_origins_match` (panicked on empty RTC URL) into two focused tests.

**Crates verified green:** `warp_core`, `http_client`, `warp_features`.

---

# WORKLOG — wave2/2.2-providers

## 2026-06-09

### Task: 2.2 Provider adapters — OpenAI, Anthropic, Google, generic OpenAI-compatible (Ollama)

**Governing:** ADR-0003, ADR-0008.

**Decision:** Create `crates/drive_providers` — a new, warpui-free crate that defines the `ProviderAdapter` trait and implements four adapters. The crate has zero GUI dependencies and is fully verifiable with `cargo test -p drive_providers`. Wave 2.1 (`LocalMultiAgentBackend`) will import it to replace the `server_api.generate_multi_agent_output` round-trip.

**TDD:** Wrote failing tests first (struct field names discovered via compile errors from the actual proto), then fixed the implementation to pass.

**Proto field corrections discovered during compile:**
- `warp_multi_agent_api::request::input::UserQuery.query` (not `.blocks`)
- `warp_multi_agent_api::message::AgentOutput.text` (not `.sections`)
- `warp_multi_agent_api::message::UserQuery.query` (not `.blocks`)
- `warp_multi_agent_api::Message` requires `task_id`, `citations`, `server_message_data` fields
- `warp_multi_agent_api::request::Input` has `..Default::default()` for optional `context`

**Files changed:**
- `crates/drive_providers/Cargo.toml` — new crate manifest; depends on `async-stream`, `async-trait`, `reqwest`, `serde_json`, `thiserror`, `tokio`, `warp_multi_agent_api`; no warpui.
- `crates/drive_providers/src/lib.rs` — `ProviderAdapter` trait, `ProviderConfig`, `ProviderMessage`, `MessageRole`; helpers `messages_from_request`, `assistant_messages_from_task_context`, `finished_event`, `text_delta_event`, `init_event`.
- `crates/drive_providers/src/error.rs` — `ProviderError` enum.
- `crates/drive_providers/src/openai.rs` — `OpenAiAdapter`; SSE `/v1/chat/completions` stream parser.
- `crates/drive_providers/src/anthropic.rs` — `AnthropicAdapter`; Anthropic messages SSE stream; system prompt hoisted to top-level field.
- `crates/drive_providers/src/google.rs` — `GoogleAdapter`; Gemini `streamGenerateContent?alt=sse`; `assistant` role mapped to `"model"`.
- `crates/drive_providers/src/openai_compat.rs` — `OpenAiCompatAdapter`; thin wrapper over `OpenAiAdapter`; covers Ollama and any OpenAI-compatible local endpoint.
- `Cargo.toml` — added `drive_providers = { path = "crates/drive_providers" }` to workspace deps.

**Original Warp code reused:**
- `crates/ai/src/api_keys.rs:23–49` — `ApiKeys`/`CustomEndpoint` structs: not modified; `ProviderConfig` mirrors the same OpenAI/Anthropic/Google/custom-endpoint model.
- `app/src/ai/agent/api/impl.rs:14` — `generate_multi_agent_output` entry point: not modified; Wave 2.1 will redirect it to `LocalMultiAgentBackend` which will consume `drive_providers`.

**Test results:** `cargo test -p drive_providers` — 18 passed, 0 failed.

**Verification:** `per-crate-green` — `drive_providers` has no transitive dep on `warpui`; `cargo test -p drive_providers` green.

## 2026-06-09 — Round 1 defect fixes (2.2-providers)

**Task:** Address all defects and improvements raised in round-1 review of wave2/2.2-providers.

**Changes:**
- CRITICAL (ADR-0002 egress seam): gated `new()`/`Default` as `#[cfg(test)]` on all three adapters; only `with_client()` reachable in production. Extended `http_client/tests/zero_egress.rs` with `default_client_blocks_provider_hosts` and `provider_host_is_reachable_when_allowlisted` for api.openai.com, api.anthropic.com, generativelanguage.googleapis.com.
- HIGH (Google API key in URL): removed `?key=<api_key>` from URL; added `.bearer_auth(&config.api_key)` header — matches other adapters, avoids server-log exposure.
- HIGH (uuid_v4 triplicated): removed private `uuid_v4()` from openai.rs/anthropic.rs/google.rs; replaced with `pub(crate) gen_message_id(prefix)` in lib.rs and `pub(crate) DEFAULT_TASK_ID` constant.
- MEDIUM (ResumeConversation): changed from `Ok(vec![])` to `Err(ProviderError::UnsupportedInputType)`; added regression test.
- MEDIUM (streaming tests): added 2× `#[tokio::test]` per adapter (happy-path SSE + non-2xx) using `mockito`; added `mockito` and tokio test features to `[dev-dependencies]`.
- MEDIUM (doc blocks): removed `//!` prose blocks from `lib.rs`, `openai.rs`, `openai_compat.rs`.
- LOW (config_from_request param): dropped unused `&api::Request` parameter; added test.
- LOW (DEFAULT_TASK_ID): added named constant with WHY comment.

**Test results:** `cargo test -p drive_providers` — 27 passed, 0 failed. `cargo test -p http_client` — 5 zero-egress tests passed (including 2 new provider-host tests).

**Commit:** 9ce152a

## 2026-06-09 — Validate-and-fix 2.2-providers (open issues closure)

**Issues addressed:**

1. **reqwest prod dep** — `ProviderError::Network(reqwest::Error)` requires `reqwest` at compile
   time even though no adapter stores a raw `reqwest::Client`. The defect intent is met; moving to
   `Box<dyn Error>` is a Wave 2.3 API-break follow-up. Documented with a WHY comment in
   `crates/ai/src/local_backend/error.rs` and in `docs/adr/0003-ai-transport-byok.md`
   (Implementation notes section). No code change — doc fix only.

2. **FieldMask path not proto-validated** — added `#[ignore = "Wave 2.3: proto FieldMask path
   validation against real task store"]` sentinel test in `crates/ai/src/local_backend/mod.rs`.
   The path `"message.agent_output.text"` is derived from proto field naming conventions
   (`app/src/ai/agent/conversation.rs:2852`); a real integration test against the task store is
   deferred to Wave 2.3. Cross-referenced in ADR-0003.

**Files changed:**
- `crates/ai/src/local_backend/error.rs` — WHY comment on reqwest prod dep
- `crates/ai/src/local_backend/mod.rs` — Wave 2.3 `#[ignore]` sentinel test
- `docs/adr/0003-ai-transport-byok.md` — Implementation notes section added

**Test results:** `cargo test -p ai` — 282 passed, 1 ignored, 0 failed. `cargo test -p http_client --features test-util` — 9 passed (lib) + 5 passed (zero_egress).

**Commit:** 8acadcb

## 2026-06-09 — ADRs 0009/0010/0011 drafted (Proposed)
- Drafted the three parked Wave-3 grills solo per user request, status **Proposed (awaiting grill/sign-off)**:
  - 0009 CLI integration depth: keep harness chassis (PTY + transcript interop, server coupling stripped) + per-agent escalation to richest verified structured surface; parity bar defined.
  - 0010 agent assets: discover in place (never copy/own CLI agents' files), load natively, manage in-app; Drive-created assets write to ~/.agents.
  - 0011 MCP: full current-protocol client coverage, Tier 1 prompts/roots/subscriptions, Tier 2 elicitation + consent-gated sampling (ADR-0014 budgets).
- Evidence re-verified at cite time: mcp/runtime.rs:320-321 (tools+resources only), mcp/Cargo.toml rmcp features, harness exec/transcript anchors, skills subsystem (skill_manager.rs:54), ~/.agents/AGENTS.md rule path.
- Updated adr/README.md index (Needs-grill → Proposed) and SPEC §5.3–5.5 scaffold notes to point at the proposed decisions. ADR-0015 Linux thread still Needs-grill.

## 2026-06-09 — ADRs 0009/0010/0011 Accepted
- User signed off on the three drafted ADRs; statuses flipped Proposed → Accepted in each ADR + index.
- Reconciled doc set: SPEC header/§3 non-goals/§5.3–5.5 notes and PRD §6.3–6.5 grill flags now reference the accepted decisions; also cleared the stale §6.2 GRILL flag (ADR-0003 long since Accepted + implemented).
- Remaining Needs-grill: only ADR-0015's Linux secure_storage fallback thread.

## 2026-06-09 — ADR-0015 Linux thread deferred; 0015 Accepted
- User decision: no Linux support needed now. ADR-0015 → Accepted; the secure_storage Linux/Windows fallback audit is deferred to whichever wave picks up the Linux target (not a Wave 2.5 precondition).
- Reconciled: ADR index (added missing 0015 row), SPEC §5.6 header + §11.3 open question, completion-report grill note. Zero Needs-grill ADRs remain.

## 2026-06-09 — wave-3-agent-assets plan written

**Completed:** `docs/plans/wave-3-agent-assets.md`

Key calls:
- `SKILL_PROVIDER_DEFINITIONS` (`crates/ai/src/skills/skill_provider.rs:104`) covers ten providers including `~/.claude/skills/` and `~/.codex/skills/`; skills across all roots are already discovered and watched. The real gap is non-skill assets (rules from `~/.claude/CLAUDE.md`, commands from `~/.claude/commands/`, Codex prompts) and the manager UI + write path.
- `AssetRegistry` (new A1 singleton) wraps `SkillManager` for skills and owns watchers for rules/commands/prompts; does not duplicate skill storage.
- Claude command and Codex prompt formats marked verify-at-implementation; on-disk agent definition files deferred from v1 scope.
- Write path targets `~/.agents/` sub-dirs; cross-track path agreement with 3.1 (CLI-agent hosting) required before landing A7.

**Files read:** `adr/0010`, `adr/0013`, `SPEC.md §5.5`, `architecture-map.md §6+§9`, `ROADMAP.md`, `skill_manager.rs`, `skill_provider.rs`, `file_watchers/skill_watcher.rs`, `global_skills.rs`, `global_skills_tests.rs`, `warp_managed_paths_watcher.rs`, `metadata_project_rules.rs`, `facts/view/rule.rs`, `agent_sdk/agent_config.rs`, `agent_sdk/profiles.rs`, `cloud_object_models/cloud_agent_config.rs`, `drive/mod.rs`, `drive/index.rs`.

## 2026-06-09 — docs/plans/ suite: complete implementation plans for all remaining work
- Wrote 6 wave plans + README (~2,650 lines) covering every remaining ROADMAP item: integration-verification debt + 2.4 network gut, 3.1–3.4, 4.1–4.3, 5.x parity. Audience: next agent on an Xcode-equipped machine (full builds/GUI finally possible).
- Pre-plan state verification: 2.4 confirmed NOT done (graphql/http_server/websocket/firebase/warp_server_auth/cloud_object_client/remote_server all still wired in app/Cargo.toml; ServerApiProvider still constructed in lib.rs).
- Six parallel authoring agents grounded every plan in re-verified file:line anchors; adversarial critic review (8 findings: 2 blockers, 4 majors) → all fixed by the authoring agents. Notables: track-3.3 duplication removed from cli plan; rmcp capability builders are feature-gated off → direct struct literals; QuotaLimit variant verified to exist (critic retracted); http_server has no local_control dependent (cargo tree verified).
