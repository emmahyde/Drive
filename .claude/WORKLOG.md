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
