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
