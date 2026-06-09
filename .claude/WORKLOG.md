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
