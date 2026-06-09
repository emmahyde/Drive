# Drive Wave 2 Completion Plan

*For a fresh agent on a full-Xcode machine. Zero conversation history assumed. The agent can run `cargo build` for the full workspace and launch the GUI. All code references have been verified against the source as of 2026-06-09 on branch `emmahyde/goofy-khayyam-4e733c` (tip of `drive/wave2`).*

---

## Index

| ID | Task | Size |
|----|------|------|
| V1 | [Full workspace build triage](#full-workspace-build-triage) | M |
| V2 | [GUI smoke test: offline run](#gui-smoke-test-offline-run) | S |
| V3 | [Native AI end-to-end smoke test](#native-ai-end-to-end-smoke-test) | S |
| V4 | [Compile-verify `local_impl.rs`](#compile-verify-local_implrs) | S |
| N1 | [Retire `ServerApiProvider` injection point](#retire-serverapiprovider-injection-point) | L |
| N2 | [Remove `graphql` and `warp_graphql_schema` crates](#remove-graphql-and-warp_graphql_schema-crates) | L |
| N3 | [Remove `cloud_object_client` and `SyncQueue`](#remove-cloud_object_client-and-syncqueue) | M |
| N4 | [Remove `websocket`, `http_server`, `remote_server`](#remove-websocket-http_server-remote_server) | M |
| N5 | [Remove `firebase` and `warp_server_auth`](#remove-firebase-and-warp_server_auth) | M |
| N6 | [Egress allowlist: provider-host semantics](#egress-allowlist-provider-host-semantics) | S |
| G  | [Final gate verification](#final-gate-verification) | S |

**Execution order (dependency graph):**

```
V1 → V2 → V3 → V4           (integration verification — do these first, on the Xcode machine)
                ↓
           N1 → N2 → N3 → N4 → N5 → N6 → G
```

V1–V4 must be done before N1: the Xcode build may reveal compile errors from Waves 1–2 edits that were never buildable. Fix those as part of V1. N1–N6 each have incremental standing-gate checks. N2 and N3 can proceed in parallel once N1 is merged.

---

## Full workspace build triage

*Run first on the Xcode machine. This is the debt payoff for degraded-mode verification.*

### Scope

Run `cargo build --workspace` and `cargo test --workspace --no-run`. Collect every compile error. Triage each error as either (a) pre-existing Wave 1–2 debt or (b) a regression introduced since the last working build. Fix forward — do not revert completed Wave 1–2 work.

### Files touched

Errors are expected in `app/` because `warpui` crate dependencies were never compiled during Waves 1–2. Anticipated hot spots (based on what was read but not compiled):

- `app/src/ai/agent/api/local_impl.rs` — the new `generate_multi_agent_output_local` function and `AppToolDispatcher`. Likely compile-clean (confirmed consistent at review time) but has never been linked.
- `app/src/lib.rs:1118-1137` — `ServerApiProvider::new` call, `LocalBackendProvider::new_local`, `ai::local_client_impl::new_stub_backend`. These are construction sites written during Wave 2 but never compiled.
- `crates/ai/src/local_backend/mod.rs` — `LocalMultiAgentBackend::new` signature; must match what `app/src/lib.rs:1131` passes.
- `crates/ai/src/local_client.rs` — `LocalAIClient::new`; must satisfy `Arc<dyn AIClient>`.

### Approach

1. `cargo build -p ai 2>&1 | head -80` first (this was green in degraded-mode). Establish a clean base.
2. `cargo build -p warp 2>&1` — first full-app attempt. Collect errors.
3. For each error: identify the file and whether it's in a Wave 1–2 changed file. Fix the type/import/trait mismatch. Do not comment out or `todo!()` stub — every fix must be a correct implementation.
4. Re-run the zero-egress audit after every batch: `cargo test -p http_client --test zero_egress`. This must stay green throughout V1.
5. On clean `cargo build`, run `cargo test --workspace --no-run` to verify tests at least compile.

### Test spec

- `cargo build --workspace` exits zero — done criterion.
- `cargo test -p http_client --test zero_egress` — 5/5 pass at every commit during fix-forward.

### Done criteria

`cargo build --workspace` exits 0. Zero-egress audit green. No `todo!()` / `unimplemented!()` introduced.

### Risk / rollback

If a Wave 1–2 edit turns out to be structurally broken (e.g., trait mismatch requiring re-design), open an issue and escalate — do not paper over with `allow(unused)` or dead-code stubs. The correct fix may require revisiting the Wave 2 seam design.

---

## GUI smoke test: offline run

*SPEC §9 "Wave 1 offline smoke test".*

### Scope

Launch the Drive GUI with no network access. Verify: terminal launches, PTY spawns a shell, AI settings screen opens without a panic, no egress occurs.

### Approach

1. `./script/bootstrap` (first-time only; idempotent on a clean checkout).
2. Disable Wi-Fi or use `pfctl` to block outbound traffic.
3. `./script/run` — launches the `warp-oss` binary.
4. Open a new terminal tab; type `echo hello`; confirm PTY echoes back.
5. Open Settings → AI; confirm the screen renders (no crash, no "server unreachable" dialog).
6. Re-enable network; confirm no outbound connections were made (check system console / `lsof -i`).

### Done criteria

Terminal launches offline, PTY functional, AI settings renders, no crash, zero egress.

---

## Native AI end-to-end smoke test

*SPEC §5.2 Wave 2.2 "env-var-gated integration smoke test". Verifies `LocalMultiAgentBackend` actually works against a real provider.*

### Scope

With a real API key, send a minimal single-turn agent request through the full stack and confirm a non-error `Finished` event arrives.

### Approach

1. Configure a provider key via Settings → AI (Anthropic or OpenAI).
2. Open a terminal; send a one-line agent prompt (e.g., "What is 2+2?").
3. Confirm the response renders in the UI without an error state.
4. Check the network log (Network tab in settings) to confirm the egress host matches the configured provider URL and nothing else.

Alternatively, run the env-var-gated test directly:

```
DRIVE_TEST_ANTHROPIC_API_KEY=<key> cargo test -p ai -- integration_smoke --ignored
```

*(The exact test name depends on what was written during Wave 2.2. If no env-var-gated test exists yet, treat the manual smoke as the gate.)*

### Done criteria

A real provider returns a response. The egress audit confirms no non-provider hosts were reached.

---

## Compile-verify `local_impl.rs`

*The file `app/src/ai/agent/api/local_impl.rs` was read and confirmed consistent during Wave 2 review but was never compiled (degraded-mode blocker). This task is satisfied by V1 if the full workspace build passes — it is listed separately to make the verification explicit.*

### Scope

Confirm `local_impl.rs` compiles as part of `cargo build -p warp` and that its public surface (`generate_multi_agent_output_local`, `mcp_peer_lookup_for`, `AppToolDispatcher`) satisfies the call sites in `app/src/ai/agent/api/impl.rs` (or wherever the dispatch branch lives).

### Done criteria

`cargo build -p warp` green. No type errors in `local_impl.rs` or its caller.

---

## Retire `ServerApiProvider` injection point

*Track 2.4 first step. `ServerApiProvider` is the load-bearing struct that holds `Arc<ServerApi>` and hands out all cloud clients. After Waves 1–2 the AI path is off the backend, so the full gut can proceed.*

### Context

As of 2026-06-09 the `app/src/lib.rs` bootstrap still calls `ServerApiProvider::new` at `:1118-1122`, stores `server_api` at `:1124`, injects `LocalAIClient` at `:1126-1127`, and then passes `server_api` (the cloud `Arc<ServerApi>`) into a long tail of constructors: `AuthManager::new` (`:1145`), `ChangelogModel::new` (`:1613`), `ServerVoiceTranscriber::new` (`:1640`), `AutoupdateState::register` (`:1879`), and several cloud-object constructors at `:1688, :1762, :1771, :1837`. The `workspace::view::WorkspaceView` struct holds `server_api: Arc<ServerApi>` at `:982`, passed in at construction `:1671`, and uses it for cloud-features calls (`get_ai_client` `:4258`, `:12903`, `:14976`; `get_referrals_client` `:2793`). `PaneGroup` holds it at `:864`, `TerminalInput` at `:1510`, `TerminalView` at `:2517`, `AuthManager` at `:92`, `RootView` at `:1612`, `ChangelogModel` at `:21`.

The retirement strategy is a **two-pass replacement**:

- **Pass A — replace trait-object accessors.** Every `get_*_client()` call that can be satisfied by a stub or a local implementation gets replaced before touching `ServerApi` itself. The stub approach: for cloud-only clients (`ReferralsClient`, `BlockClient`, `WorkspaceClient`, `TeamClient`, `ObjectClient`), create a no-op local impl inside `app/src/server/server_api/` that returns `Err("not supported in local mode")` for all methods. For `AuthClient`, the already-existing local `AuthStateProvider` satisfies the read sites.
- **Pass B — remove `ServerApiProvider` registration.** Once every call site that reached `ServerApiProvider` has been migrated off, delete the `ctx.add_singleton_model(... ServerApiProvider::new ...)` block at `app/src/lib.rs:1118-1122`.

### Files touched

Primary:
- `app/src/lib.rs:1118-1137` — remove `ServerApiProvider::new`, keep `LocalBackendProvider` setup.
- `app/src/server/server_api.rs` — keep as a module stub (other files still import from it); add local no-op impls of `ReferralsClient`, `BlockClient`, `WorkspaceClient`, `TeamClient`, `ObjectClient`.
- `app/src/workspace/view.rs:982, :1671, :2558, :2727, :2793, :4258, :12903, :14976` — remove `server_api` field; replace `get_ai_client` calls with `LocalBackendProvider`; replace `get_referrals_client` with the no-op local impl.
- `app/src/auth/auth_manager.rs:92, :102, :118-122, :351` — replace `ServerApiProvider::as_ref(ctx).get_auth_client()` with `AuthStateProvider::as_ref(ctx)`.
- `app/src/settings/privacy.rs:244` — same auth replacement.
- `app/src/workspace/global_actions.rs:177` — same.
- `app/src/pane_group/mod.rs:864, :969, :3000` — remove `server_api` field; replace `get_block_client` with no-op stub.
- `app/src/changelog_model.rs:21-26` — remove `server_api` field (changelog no longer fetches from server).
- `app/src/autoupdate/mod.rs:111`, `autoupdate/channel_versions.rs:16` — autoupdate was already removed in Wave 1.4; confirm dead and delete.
- `app/src/terminal/view.rs:2517`, `terminal/input.rs:1510, :2071` — remove `server_api` field; replace any `get_*` calls with no-op stubs or direct local paths.
- `app/src/root_view.rs:1612`, including `:1634` where `ServerApiProvider::as_ref` is called — migrate.
- Test files: `app/src/root_view_tests.rs:7,11`, `app/src/cloud_object/model/model_tests.rs:35,86`, `app/src/auth/auth_manager_tests.rs:12,15`, `app/src/workspace/view_tests.rs:58,95,101,120,218,224`, `app/src/pane_group/mod_tests.rs:79,115` — replace `ServerApiProvider::new_for_test()` with local test stubs.

Secondary (cloud-only modules that become dead once `ServerApi` is not threaded through):
- `app/src/server/cloud_objects/update_manager.rs:226` — test uses `ServerApiProvider::new_for_test().get_cloud_objects_client()`; replace with a mock `ObjectClient`.
- `app/src/ai/agent_sdk/harness_support.rs:101, :147, :181, :221` — calls `get_harness_support_client()`; replace with a no-op stub (cloud harness-support is not invoked in local mode).
- `app/src/ai/agent_sdk/integration.rs:44, :220, :264` — `get_integrations_client()`; replace with no-op stub.
- `app/src/ai/agent_sdk/agent_config.rs:90` — same.
- `app/src/ai/get_relevant_files/remote_search/native.rs:129` — `store_client: Arc<ServerApi>` directly; replace with a no-op `ObjectClient` stub or gate behind `#[cfg(feature = "remote_search")]` and remove the feature.
- `app/src/ai/agent_sdk/driver/attachments.rs:36` — `http_client: Arc<ServerApi>` directly (used for presigned upload); replace with `Arc<http_client::Client>` from the shared local HTTP client.
- `app/src/settings_view/update_environment_form.rs:1307, :1521` — `get_integrations_client()`; stub.
- `app/src/settings_view/platform/create_api_key_modal.rs:284, :385` and `platform/expire_api_key_button.rs:49` — `get_auth_client()` for Warp API-key management; these are Warp-account features; remove the UI entirely or stub as "not available in local mode".
- `app/src/settings_view/mod.rs:1144, :1215` — `get_block_client`, `get_referrals_client`; stub.
- `app/src/terminal/shared_session/viewer/network.rs:391, :457, :525` and `sharer/network.rs:794, :1063` — session sharing; these use `get_auth_client()` for WebSocket auth. Session-sharing is a cloud feature removed in Wave 1.4; confirm dead and delete.

### Approach

1. Add local no-op impls for each removed cloud client trait (one struct per trait, all methods return `Err`).
2. Work through the call-site list top-down in `lib.rs` → `workspace/view.rs` → `pane_group` → terminal → settings. Each batch is a separate commit.
3. After each batch: `cargo check -p warp` (faster than full build during iteration), then `cargo test -p http_client --test zero_egress`.
4. When all call sites are migrated: delete `ctx.add_singleton_model(... ServerApiProvider::new ...)` at `lib.rs:1118-1122`. The `server_api` local variable then becomes unused; its construction chain (`ServerApiProvider::new` → `ServerApi::new`) can be deleted but must wait until [[#Remove graphql and warp_graphql_schema crates]] is done (ServerApi itself depends on graphql types).

### Test spec

- `cargo build --workspace` green after every commit.
- Zero-egress audit stays 5/5.
- `cargo test -p warp` passes (no panics in test-util stubs).

### Done criteria

`ServerApiProvider` is not constructed in any non-test path. `server_api: Arc<ServerApi>` fields are gone from all app structs. `get_*_client()` call sites resolved to local stubs or removed. Zero-egress audit green.

### Size: L

---

## Remove `graphql` and `warp_graphql_schema` crates

*The `warp_graphql` crate (at `crates/graphql`) and `warp_graphql_schema` are the GraphQL client layer. They cannot be removed until N1 is complete — `ServerApi` is the main consumer.*

### Context

After N1, `ServerApi` itself becomes the last user of `warp_graphql`. The crate is imported in:

- `app/src/server/server_api.rs` — `send_graphql_request` at `:630`; all `*Client` submodule impls use `warp_graphql` query/mutation types.
- `app/src/root_view.rs:22` — `use warp_graphql::billing::StripeSubscriptionPlan` (billing UI).
- `app/src/settings/privacy.rs:11` — `use warp_graphql::mutations::update_user_settings::UpdateUserSettingsInput`.
- `app/src/auth/auth_manager.rs:12`, `workspace/global_actions.rs:5` — `warp_graphql::mutations::create_anonymous_user`.
- `app/src/auth/user_properties.rs:1` — `warp_graphql::queries::get_user::UserOutput`.
- `app/src/workspace/view/build_plan_migration_modal.rs:10`, `free_tier_limit_hit_modal.rs:9`, `cloud_agent_capacity_modal/mod.rs:8` — billing types.
- `app/src/terminal/buy_credits_banner.rs:10-11`, `enable_auto_reload_modal.rs:7` — billing types.
- `app/src/cloud_object/mod.rs:15-16` — `UpdatedObjectInput`, `ServerTimestamp`.
- `app/src/cloud_object/model/view.rs:5`, `model/persistence.rs:8` — `ServerTimestamp`.
- `crates/ai/src/index/full_source_code_embedding/mod.rs` — many `warp_graphql::full_source_code_embedding::*` type conversions; `FragmentLocationInput` at `:24`.
- `crates/cloud_object_models/src/server_cloud_object.rs`, `user_profile.rs` — graphql scalar types.
- `app/Cargo.toml:236` — `warp_graphql.workspace = true`.

### Files touched

- `app/src/server/server_api.rs` and all its submodules (`ai.rs`, `auth.rs`, `block.rs`, etc.) — delete cloud method bodies; the trait definitions stay but implementations return `Err`.
- `app/src/root_view.rs` — remove billing type imports; remove or disable billing-UI code paths (these are dead in local mode — no subscription plans).
- `app/src/settings/privacy.rs` — remove `UpdateUserSettingsInput`; the privacy settings that called server-sync become local-only writes.
- `app/src/auth/auth_manager.rs`, `workspace/global_actions.rs` — remove anonymous-user mutation references.
- `app/src/auth/user_properties.rs` — remove graphql user type; replace with local user type from `warp_server_auth::user`.
- `app/src/workspace/view/build_plan_migration_modal.rs`, `free_tier_limit_hit_modal.rs`, `cloud_agent_capacity_modal/mod.rs` — these are billing modals that are unreachable in local mode; delete or `#[cfg(feature = "cloud")]`-gate them.
- `app/src/terminal/buy_credits_banner.rs`, `enable_auto_reload_modal.rs` — same.
- `app/src/cloud_object/mod.rs`, `model/view.rs`, `model/persistence.rs` — replace `ServerTimestamp` with a local timestamp type (`chrono::DateTime<Utc>` or a newtype); replace `UpdatedObjectInput` with a local equivalent or remove the sync-push path entirely.
- `crates/ai/src/index/full_source_code_embedding/mod.rs` — drop `warp_graphql` type conversions; the codebase-embedding feature is already removed from `LocalAIClient` (SPEC §5.2 "SearchCodebase dropped"). Gate the entire `full_source_code_embedding` module behind a `local_codebase_search` feature flag and exclude it from default features.
- `crates/cloud_object_models/src/server_cloud_object.rs`, `user_profile.rs` — replace graphql scalars with local types.
- `app/Cargo.toml:236` — remove `warp_graphql.workspace`.
- `Cargo.toml` (workspace root) — remove `warp_graphql` and `warp_graphql_schema` from `[workspace.members]` and `[workspace.dependencies]`.

### Approach

1. Gate the codebase-embedding module first (self-contained, no impact on runtime): add `local_codebase_search` feature to `crates/ai/Cargo.toml`; wrap the `full_source_code_embedding` mod declaration in `#[cfg(feature = "local_codebase_search")]`; remove from default features.
2. Replace `ServerTimestamp` in cloud_object_models with `i64` (unix millis) or `chrono::DateTime<Utc>`. Update all call sites.
3. Delete cloud billing modals (they have no local equivalent and are not reachable without a Warp account).
4. Remove graphql imports from `auth_manager.rs`, `user_properties.rs`, `privacy.rs`.
5. Delete `ServerApi`'s graphql method bodies; keep the trait impls returning `Err` as local stubs so no downstream call site needs updating in this step.
6. Remove `warp_graphql` from `app/Cargo.toml`.
7. `cargo check -p warp` → fix remaining errors.
8. When `warp_graphql` is no longer referenced: remove it from the workspace `Cargo.toml` and delete `crates/graphql/` and `crates/warp_graphql_schema/`.

### Test spec

- `cargo build --workspace` green after each step.
- Zero-egress audit stays 5/5.
- No reference to `warp_graphql` in any `*.rs` file: `rg 'warp_graphql' crates/ app/src/ --include="*.rs"` returns nothing.

### Done criteria

`warp_graphql` and `warp_graphql_schema` are absent from `Cargo.toml` (workspace root). The `crates/graphql/` and `crates/warp_graphql_schema/` directories are deleted. Build passes. Egress audit green.

### Size: L

---

## Remove `cloud_object_client` and `SyncQueue`

*`cloud_object_client` is the GraphQL sync transport. Keep `cloud_objects`, `cloud_object_models`, `cloud_object_persistence` (local CRUD). SPEC §5.8, architecture-map §9.*

### Context

`cloud_object_client` provides the `ObjectClient` trait impl (GraphQL-backed) and `GuestIdentifier`/`AccessLevel` types. It depends on `warp_graphql`. Its usages:

- `app/src/cloud_object/mod.rs:980` — `pub use cloud_object_client::{…}`.
- `app/src/cloud_object/model/actions.rs:4` — `pub use cloud_object_client::{…}`.
- `app/src/server/server_api.rs` — `get_cloud_objects_client()` accessor (`:1553`) returns `Arc<dyn ObjectClient>` backed by `ServerApi`.
- `app/src/lib.rs:1688, :1762, :1771, :1837` — calls to `get_cloud_objects_client()` for `SyncQueue` construction.
- `app/Cargo.toml:84` (prod dep) and `:417` (dev dep with `test-util` feature).

`SyncQueue` at `app/src/server/sync_queue.rs` registers models per cloud-object family and drives the upload path. It is constructed in `lib.rs` around `:1709-1748`. The Wave 1.3 strip already neutralized behavior (no transport calls) but the construction path remains.

### Files touched

- `app/src/server/sync_queue.rs` — delete the file entirely (all SyncQueue construction paths were already dead after Wave 1.3).
- `app/src/lib.rs:1688-1848` — remove the `SyncQueue` construction block and calls to `get_cloud_objects_client()`.
- `app/src/cloud_object/mod.rs:980` — remove re-export from `cloud_object_client`; replace any types used downstream with local equivalents or remove.
- `app/src/cloud_object/model/actions.rs:4` — same.
- `app/src/server/server_api.rs:1553` — remove `get_cloud_objects_client()` accessor (already replaced by local no-op in N1).
- `app/Cargo.toml:84, :417` — remove `cloud_object_client` from both prod and dev dependencies.
- `Cargo.toml` (workspace root) — remove `cloud_object_client` from members and dependencies.
- `crates/cloud_object_client/` — delete.

### Approach

1. Delete `sync_queue.rs`; fix compile errors in `lib.rs` from the removal.
2. Remove `get_cloud_objects_client` call sites in `lib.rs` (they were seeding the now-deleted SyncQueue).
3. Remove re-exports from `cloud_object/mod.rs` and `actions.rs`; trace any type uses downstream and replace with local types.
4. Remove the crate from Cargo manifests and delete the directory.

### Test spec

- `cargo build --workspace` green.
- Zero-egress audit 5/5.
- `rg 'cloud_object_client' --include="*.rs"` returns nothing.

### Done criteria

`cloud_object_client` crate deleted. `SyncQueue` deleted. No `ObjectClient` graphql path reachable. Local CloudModel CRUD (via `cloud_objects`/`cloud_object_models`/`cloud_object_persistence`) still passes its tests.

### Size: M

---

## Remove `websocket`, `http_server`, `remote_server`

*These three crates serve cloud connectivity surfaces that have no role in local mode.*

### Context

**`websocket`** — used for RTC and session-sharing WebSocket connections. Wave 1.4 removed the RTC and session-sharing feature paths. Remaining references:
- `app/Cargo.toml:249` — prod dep.
- `app/src/lib.rs:594` — `ChannelState::override_ws_server_url` — this is a URL override for staging; delete along with the `ws_server_url` override CLI flag.
- `app/src/terminal/shared_session/` — the entire session-sharing networking layer; Wave 1.4 should have removed these but any lingering transport code is also removed here.

**`http_server`** — localhost HTTP server for app-installation-detection and profiling endpoints. Used at `app/src/lib.rs:2012`: `http_server::HttpServer::new(routers, ctx)`. The `app_installation_detection::make_router()` and `profiling::make_router()` routers are local-only (no egress, no cloud auth). This crate is **not** a zero-egress concern; it is purely localhost. However it is listed in the ROADMAP 2.4 removal set.

*Verified (2026-06-09):* `cargo tree -i http_server` shows only one consumer — `warp v0.1.0 (app/)`. `local_control` does **not** depend on `http_server`; the `warp-cli` bridge is unaffected by its deletion. `http_server` can be deleted outright; replace the `http_server::HttpServer::new(routers, ctx)` call at `app/src/lib.rs:2012` with a direct Axum router or remove if the installation-detection and profiling endpoints are unused in the Drive build.

**`remote_server`** — the daemon mode for running Warp as a remote SSH-accessible server. Removed in Wave 1.4. Verify no remaining usages:
```
rg 'remote_server' app/src/ crates/ --include="*.rs"
```
If clean: remove from `Cargo.toml` and delete directory.

### Files touched

- `app/Cargo.toml:249` — remove `websocket`.
- `app/src/lib.rs:594, :2012` — remove ws_server_url override; remove `http_server::HttpServer::new` or replace.
- `app/src/terminal/shared_session/` — audit for leftover transport code; delete.
- `app/Cargo.toml` (websocket, http_server, remote_server entries) — remove.
- `Cargo.toml` (workspace root) — remove from members and dependencies.
- `crates/websocket/`, `crates/http_server/`, `crates/remote_server/` — delete.

### Test spec

- `cargo build --workspace` green.
- Zero-egress audit 5/5.
- `rg 'websocket::\|http_server::\|remote_server::' --include="*.rs"` returns nothing.

### Done criteria

All three crates deleted. No references remain. Build and egress audit green.

### Size: M

---

## Remove `firebase` and `warp_server_auth`

*Firebase auth and the auth-state wrapper. Wave 1.2 stubbed `AuthState` to a permanent local user; this task removes the crates entirely once all callers are migrated off.*

### Context

**`firebase`** — used in dev-dependencies only (`app/Cargo.toml:412`) for integration test fixtures (e.g., `app/src/bin/integration.rs:30` sets `firebase_auth_api_key`). After Wave 1.2 the live Firebase credential path is dead. Remove from dev-deps; delete integration test fixtures that reference it.

**`warp_server_auth`** — provides `AuthState`, `AuthStateProvider`, `user`, `user_uid`, `credentials`. Wave 1.2 stubbed `AuthState::initialize` to return a permanent local user; the crate is still compiled because `app/src/auth/mod.rs:13` re-exports it:
```rust
pub use warp_server_auth::{auth_state, credentials, user, user_uid};
```
And `app/src/crash_reporting/mod.rs:27` uses `warp_server_auth::anonymous_id::get_or_create_anonymous_id`.

The `warp_server_auth` crate is also in `app/Cargo.toml:239` (prod) and `:428` (dev-dep with `test-util`).

Strategy: the `AuthState` struct and its local-user impl can either stay in `warp_server_auth` (keeping the crate but gutting its network internals) or be moved into `app/src/auth/` as a local type. SPEC §5.7 defers the decision to remove `AuthState` shim entirely; for Wave 2.4 the goal is to remove the `firebase` crate and the `warp_server_auth/credentials.rs` Firebase token path (which makes `securetoken.googleapis.com` / `identitytoolkit.googleapis.com` requests). The crate may stay as a stripped shim.

`app/src/features.rs:472` has `#[cfg(feature = "skip_firebase_anonymous_user")]` — this feature guard was the Wave 1.2 bypass; confirm it is the default path now and remove the `#[cfg]` guard (always skip).

`app/Cargo.toml:655` lists `skip_firebase_anonymous_user` as a feature and `:980` defines it as an empty feature — remove both since it should always be true now.

### Files touched

- `crates/firebase/` — verify it is only in dev-dependencies; delete.
- `app/Cargo.toml:412` — remove `firebase` from dev-deps.
- `app/src/bin/integration.rs:30` — remove `firebase_auth_api_key` field.
- `crates/warp_server_auth/src/credentials.rs` — remove Firebase token refresh path (`securetoken.googleapis.com` calls); replace with a no-op that returns a permanent local credential.
- `app/src/crash_reporting/mod.rs:27` — remove `get_or_create_anonymous_id` (crash reporting was stripped in Wave 1.1; confirm the crash_reporting module is already gated behind `#[cfg(feature = "crash_reporting")]` and remove the firebase import).
- `app/src/features.rs:472` — remove `skip_firebase_anonymous_user` cfg guard; the anonymous user skip is always active.
- `app/Cargo.toml:655, :820, :980` — remove `skip_firebase_anonymous_user` feature definition and references.
- `app/src/root_view.rs` — confirm that the `SkipFirebaseAnonymousUser` path at `:1691` (already the always-taken path from Wave 1.2) no longer needs the feature flag; remove the conditional.

If `warp_server_auth` is otherwise clean (no more Firebase network calls): leave as a stripped shim for the types it exports. A complete removal (moving types to `app/src/auth/`) is deferred per SPEC §5.7.

### Test spec

- Zero-egress audit: confirm `securetoken.googleapis.com` and `identitytoolkit.googleapis.com` appear in the explicit negative assertions and are not contacted.
- `cargo build --workspace` green.
- `rg 'firebase::' --include="*.rs"` returns nothing outside `crates/firebase/` itself.

### Done criteria

`firebase` crate deleted (removed from all Cargo manifests). Firebase token-refresh network path removed from `warp_server_auth`. `skip_firebase_anonymous_user` feature gone. Egress audit green with explicit negative assertions for both Firebase hosts.

### Size: M

---

## Egress allowlist: provider-host semantics

*ROADMAP 2.4: "Updates the audit allowlist to permit the one user-configured provider host only." ADR-0002 Decision: "allowlist is populated only from user config, never with defaults."*

### Context

The Wave 1 egress enforcement installed a default-deny allowlist at `http_client::Client::execute_inner` (`crates/http_client/src/lib.rs:356`) via the `before_request_sent` hook (field `:64`, invoked `:363`). After Waves 1–2, MCP and LLM endpoints are the only intentional outbound targets. The allowlist must be populated at construction time from:

1. The user-configured provider endpoint (from `ApiKeys` / `CustomEndpoint` in `crates/ai/src/api_keys.rs:23,33`).
2. Any user-configured MCP server URL (from the MCP server list, `crates/mcp/src/runtime.rs`).

The current allowlist state (from Wave 1.2) permits some placeholder entries. After the network gut, tighten it: the allowlist must contain *only* the hosts above, and the zero-egress audit must assert that any request to a host not in this dynamic set is rejected at `execute_inner`.

### Files touched

- `crates/http_client/src/lib.rs` — update the allowlist hook to accept a `Vec<String>` of allowed hosts at construction time; expose a `add_allowed_host(host: &str)` method for runtime extension.
- `app/src/lib.rs` — at the point where the shared HTTP client is constructed (currently via `ServerApiProvider::get_http_client()`, which will be gone after N1; the client construction moves here), populate the allowlist from `ApiKeyManager` (for provider host) and from the MCP manager (for MCP server hosts). Register a callback so that when the user updates their provider config, the allowlist is updated.
- `crates/http_client/tests/zero_egress.rs` — update the audit test's allowlist assertions to match the new semantics: the allowlist starts empty; add explicit negative assertions for the full removed-hosts list (Firebase, RudderStack, Sentry, `iamcredentials.googleapis.com`, `app.warp.dev`, `rtc.app.warp.dev`, `releases.warp.dev`).

### Test spec

`cargo test -p http_client --test zero_egress` — all 5 existing cases pass plus any new assertions. Confirm a request to `app.warp.dev` with a populated allowlist (containing only a provider host) is rejected and returns an error.

### Done criteria

Allowlist contains only user-configured provider + MCP hosts. Requests to any other host fail at `execute_inner`. Audit test green with the full negative assertion list.

### Size: S

---

## Final gate verification

*ROADMAP 2.4 gate (P1): "native agent talks directly to your provider with your key; secrets local; zero egress except the provider you configured."*

### Checklist

Run all of the following and confirm each passes before declaring Wave 2 complete:

1. `cargo build --workspace` — exits 0.
2. `cargo test -p http_client --test zero_egress` — 5/5 pass; all negative assertions present.
3. `cargo test --workspace --lib` — no test regressions.
4. GUI offline smoke (see [[#GUI smoke test: offline run]]) — terminal launches, PTY functional, no crash, zero egress.
5. Native AI smoke with a real key (see [[#Native AI end-to-end smoke test]]) — provider responds, only provider host in egress log.
6. `rg 'warp_graphql\|cloud_object_client\|remote_server\|firebase::' crates/ app/src/ --include="*.rs"` — returns nothing (crates gone).
7. `rg 'ServerApiProvider' app/src/ --include="*.rs"` — returns nothing outside `server_api.rs` itself (provider removed from construction paths).
8. `cargo tree -i warp_graphql` — package not found (crate fully absent from the dependency graph).

### Done criteria

All 8 checks pass. Commit message cites `drive/wave2 → wave-2-complete` and references this plan.

---

## Standing gates

These must stay green **throughout** the execution of every task above, not just at the end.

| Gate | Command | Minimum |
|------|---------|---------|
| Zero-egress audit | `cargo test -p http_client --test zero_egress` | 5/5 |
| Workspace build | `cargo build --workspace` | exit 0 |
| No `todo!()` / `unimplemented!()` introduced | `rg 'todo!\|unimplemented!'` on changed files | 0 new |

---

## Ordering and dependency graph

```
V1 (full build triage)
  └─ V2 (offline smoke)
       └─ V3 (AI e2e smoke)
            └─ V4 (confirm local_impl compiles — satisfied by V1)
                 └─ N1 (retire ServerApiProvider injection)
                       ├─ N2 (remove graphql crates)  ← can parallelize with N3 once N1 merged
                       └─ N3 (remove cloud_object_client + SyncQueue)
                             └─ N4 (remove websocket/http_server/remote_server)
                                   └─ N5 (remove firebase/warp_server_auth)
                                         └─ N6 (egress allowlist tighten)
                                               └─ G (final gate)
```

N2 and N3 have no shared files and can be worked in parallel once N1 is committed. N4 and N5 are largely independent and can also parallelize. N6 is a short task and can be done alongside N5.

---

## Open questions

1. **`warp_server_auth` full deletion vs. keep-as-shim.** SPEC §5.7 defers the decision to delete `AuthState` entirely until call sites are "naturally refactored." For Wave 2.4, the safe path is to strip the Firebase network calls and leave the crate as a type-exporting shim. A complete removal (moving `AuthState` / `UserUid` / `credentials` into `app/src/auth/`) is a Wave 5 clean-up task.

2. **`warp_server_client` crate.** Not in this plan's explicit scope (the ROADMAP lists it as remove but it was not named in the 2026-06-09 verified state description). Verify with `cargo tree -i warp_server_client` whether it is still a dependency after N1–N5. If it becomes unreferenced, delete it in the N5 commit.

3. **`onboarding` and `channel_versions` crates.** Also in the SPEC §4.1 remove list and ROADMAP 1.4. Confirm they are already inert from Wave 1.4. If they still appear in `app/Cargo.toml`, remove them alongside N4.

---

## Rollback strategy

Each task is a separate commit (or a short commit chain). If a task introduces a regression:

- Revert to the last green `cargo build --workspace` commit.
- The zero-egress audit is the canary — if it goes red, revert immediately.
- Cloud-client stubs (N1) are additive; they can be reverted without affecting Wave 2 AI functionality, which uses `LocalBackendProvider` and `LocalAIClient` exclusively.
- Crate deletion commits (N2–N5) are the highest-risk steps; run the full gate checklist before pushing each one.
