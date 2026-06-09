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
