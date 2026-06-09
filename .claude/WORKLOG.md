# WORKLOG — wave1/1.3-sync-strip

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
