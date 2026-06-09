# ADR-0006: Keep Diesel/SQLite local-first; drop cloud-object sync

- **Status:** Accepted
- **Date:** 2026-06-08
- **Deciders:** project author

## Context

Drive stores everything locally and syncs nothing. Warp already persists to local SQLite, with cloud "Warp Drive" sync layered on top. We keep the local store and remove the sync layer.

## Technical context

From `architecture-map.md` §9 (core map + verified *Cloud-sync internals*, 2026-06-08):

- `crates/persistence` — Diesel + SQLite, ~51 tables; `persistence::initialize` degrades gracefully to `None` on failure (`app/src/lib.rs:1193`). Writes happen even when logged out.
- **Local SQLite is the source of truth; sync is a thin layer on top.** Cloud objects load from dedicated local tables into `cloud_objects` (`app/src/persistence/sqlite.rs:2621-2642`; `app/src/lib.rs:1246-1249`), seed the in-memory `CloudModel` repository (`app/src/cloud_object/model/persistence.rs:110-133`), and features read from `CloudModel` — never from the cloud client (`app/src/workflows/manager.rs:8`).
- **The local store vs the sync transport (verified seam):** `CloudModel` + the `cloud_objects` / `cloud_object_models` / `cloud_object_persistence` crates are the **local CRUD layer** (the workflow/notebook SQLite adapters live in `cloud_object_models/*/persistence.rs`). Only `SyncQueue` (`app/src/server/sync_queue.rs`), the `cloud_object_client` crate, the `get_cloud_objects_client` → `Arc<dyn ObjectClient>` graphql path (`app/src/server/server_api.rs:1624`), and the RTC server-push are the sync transport.
- Cloud-keyed tables (`workspaces`, `teams`, `team_*`, `user_profiles.firebase_uid`, `current_user_information`, `cloud_objects_refreshes`, `object_*`, `server_experiments`) simply stay empty when offline — they don't block the terminal or persistence init.

## Decision drivers

- Full local CRUD; no cloud source of truth.
- Keep workflows / notebooks / settings locally (needed for parity, ADR-0012).
- Clean removal without orphaning read paths.

## Considered options

1. **Keep the local store; remove the sync layer + cloud-keyed tables.**
2. **Keep all tables; no-op the sync transport** — leaves dead schema and cloud read paths.
3. **Build a fresh local store** — wasteful; the SQLite layer already works offline.

## Decision

We will keep `crates/persistence` as the **source of truth**, remove the cloud-sync **transport**, and drop the cloud-keyed tables. Terminal, AI/agent, workflow, notebook, and project tables are retained.

> **Decision-scope correction (applied 2026-06-08, post-verification).** The core decision is unchanged — *keep the local store, drop sync* — but its crate-level scope was overstated and has been corrected in place. **Original wording:** "remove the `cloud_object_*` crates and the `CloudModel` / `SyncQueue` init." **Why it was wrong:** the verified sync map (`architecture-map.md` §9 *Cloud-sync internals*) shows `CloudModel` and the `cloud_objects` / `cloud_object_models` / `cloud_object_persistence` crates are the **local CRUD store** — removing them deletes local read/write for workflows, notebooks, env vars, MCP servers, agent config, facts, preferences, folders. **Corrected scope:** remove only the sync *transport* — `SyncQueue`, the `cloud_object_client` crate, the `ObjectClient` graphql path, and the RTC server-push; keep the three crates + `CloudModel`. `architecture-map.md` §2's partition has been updated to match. This is a factual scoping fix to an Accepted ADR, not a reversal, so it is corrected here rather than superseded.

## Consequences

- **Positive:** local-first parity for workflows/notebooks/settings; nothing leaves the disk.
- **Verified (resolves the prior caveat):** read paths do **not** call the cloud client — features read through the in-memory `CloudModel` repository seeded from local SQLite (`app/src/cloud_object/model/persistence.rs:110-133,284`; `app/src/workflows/manager.rs:8`). Cutting sync is safe **provided** `CloudModel` + the three local crates are kept and only the transport is removed (see the correction above and `architecture-map.md` §9).
- **Negative / cost:** the cut is at the `SyncQueue`/`ObjectClient` boundary, not a clean crate deletion — sync-state fields on local objects (`has_pending_content_changes`, `mark_object_as_synced`, retry counts) go inert and must be neutralized in place (`app/src/lib.rs:1709-1748`; `crates/cloud_object_persistence/src/lib.rs:17-25`).
- **Neutral / follow-ups:** prune the dropped tables from migrations; `channel_versions` is autoupdate, not sync (cut with ADR-0005, not here).

## References

- `architecture-map.md` §9 (incl. *Cloud-sync internals*, verified 2026-06-08).
- Source: `crates/persistence/src/schema.rs`; `app/src/lib.rs:1193,1246-1249,1700-1748`; `app/src/persistence/sqlite.rs:2621-2642`; `app/src/cloud_object/model/persistence.rs:110-133,284`; `app/src/server/sync_queue.rs`; `app/src/server/server_api.rs:1624`; `crates/cloud_object_models/src/lib.rs:14-28`.
- Related: ADR-0012 (parity), ADR-0005 (`channel_versions`/autoupdate).
