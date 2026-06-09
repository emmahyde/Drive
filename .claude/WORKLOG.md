# WORKLOG — wave1/1.4-phonehome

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
