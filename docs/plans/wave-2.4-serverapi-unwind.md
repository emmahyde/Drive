# Wave 2.4 — `ServerApiProvider` + `server::graphql` Unwind

*Written 2026-06-14 at `main` (post first-green-build checkpoint `c807298`). Audience: the implementing agent on a Metal-capable machine. This is the sequencing plan under [SPEC.md §5.9](../SPEC.md) (the network gut) and [ADR-0006](../adr/0006-local-persistence.md) (keep local CRUD, drop sync transport).*

This plan covers the **last load-bearing tether** of track 2.4: removing the `ServerApiProvider` / `ServerApi` god-object and the `server::graphql` re-export layer it stands on. Waves 1–2 neutralized *behavior* (all client methods are no-ops or `NoopObjectClient`); this plan removes the *wiring*.

## The shape of the problem

`ServerApi` (`app/src/server/server_api.rs:1437`+) is a single struct that is the **sole impl of every cloud client trait**. `ServerApiProvider::get_*_client()` (`:1533–1578`) all return `self.server_api.clone()` cast to a different `dyn Trait`:

| Accessor | Trait | Runtime state |
|----------|-------|---------------|
| `get()` | `Arc<ServerApi>` | used by `ChangelogModel`, `CodebaseIndexManager`, `AIRequestUsageModel` |
| `get_ai_client` | `AIClient` (~60 methods) | streaming already bypassed via `generate_multi_agent_output_local` (§5.2); trait still called ×3 in `view.rs` for non-stream methods |
| `get_block_client` | `BlockClient` | `pane_group/mod.rs:3000` |
| `get_referrals_client` | `ReferralsClient` | `view.rs:2793` |
| `get_cloud_objects_client` | `ObjectClient` | **already `NoopObjectClient`** (ADR-0006) — done |
| `get_workspace_client` / `get_team_client` / `get_integrations_client` / `get_harness_support_client` | resp. traits | check for live callers; most are cloud-only |
| `get_auth_client` | `AuthClient` | separate `self.auth_client` — local-user stub (§5.7), **keep or stub** |
| `get_http_client` | `Arc<http_client::Client>` | the shared client; see invariant below |

`server::graphql` (`app/src/server/graphql/mod.rs`) is a thin re-export of `warp_graphql::client::{get_request_context, get_user_facing_error_message, GraphQLError}` + `default_request_options()` + `schema`. Its only consumers are the `server_api/*` submodules (error formatting) plus `auth_manager.rs:30` and `workspaces/gql_convert.rs:67`. **It cannot be deleted until `server_api` is gone** — it has no independent life.

## Invariants (do not break)

1. **Zero-egress stays green** (ADR-0002). The real chokepoint is `http_client::Client::execute_inner` (`crates/http_client/src/lib.rs:356`), one layer *below* `ServerApiProvider`. Removing the provider does not touch egress safety — but the shared `http_client::Client` it owns (`get_http_client`) must be re-homed, not dropped, if any kept consumer needs it. Re-verify `cargo test -p http_client --test zero_egress` (5/5) after each task.
2. **Keep local CRUD** (ADR-0006). `CloudModel`, the `cloud_objects`/`cloud_object_models`/`cloud_object_persistence` crates, and `cloud_objects/update_manager` **stay**. `ObjectClient` is already `NoopObjectClient`; do not remove the trait, only the cloud impl (already done).
3. **Build stays green.** The tree is at its first full green build. Land each task as its own commit and keep it green; this is a fix-forward refactor, not a rewrite.

## Sequenced tasks

Order matters: each task removes the callers that make the next deletion compile-clean. **Do not delete `server_api` or `graphql` first** — strip their consumers, then the modules fall out.

| ID | Task | Size | Unblocks |
|----|------|------|----------|
| U1 | **Audit each kept-feature consumer of `get()`** (`ChangelogModel`, `CodebaseIndexManager`, `AIRequestUsageModel`). Decide per feature: kept-but-local (re-home off `ServerApi`) or cloud-only (remove). These three are the only non-trait runtime `get()` users. | M | U5 |
| U2 | **Retire the non-AI cloud client traits.** For `BlockClient` (block sharing), `ReferralsClient`, `WorkspaceClient`, `TeamClient`, `IntegrationsClient`, `HarnessSupportClient`: each is cloud-only per §5.9. Remove the call sites (`view.rs:2793`, `pane_group/mod.rs:3000`, …), then the trait + `get_*_client` accessor + `server_api/{block,referral,workspace,team,integrations,harness_support}.rs`. | L | U4 |
| U3 | **Collapse the `AIClient` trait surface.** Streaming already routes to `LocalAIClient` (§5.2). Identify the remaining ~3 non-stream `get_ai_client()` calls in `view.rs` (`:4258, :12903, :14976`); each is a cloud feature (usage/billing/conversation sync). Remove or local-stub them, then drop `ServerApi`'s `AIClient` impl and `server_api/ai.rs`'s cloud methods. **Coordinate with Wave 4 budgets** — `AIRequestUsageModel` (U1) is the metering seam. | L | U4 |
| U4 | **Delete `ServerApi` + `ServerApiProvider`.** Once U1–U3 leave only `get_auth_client` + `get_http_client`, decide: (a) keep a minimal `HttpClientProvider` singleton owning the `Arc<http_client::Client>` + auth stub, or (b) fold both into existing models. Delete `server_api.rs`'s god-object, the `pub mod` lines, and the `lib.rs:1128` construction + `:204` import. Update all `new_for_test()` callers (root_view, pane_group_tests, test_util/terminal, ai_assistant/requests, cloud_objects/test_utils). | L | U5, U6 |
| U5 | **Delete `server::graphql`.** With `server_api/*` gone, its only remaining users are `auth_manager.rs:30` and `workspaces/gql_convert.rs:67`. Re-home or remove those (the gql error-formatting is cloud-path; `gql_convert` likely dies with workspace sync). Drop `pub mod graphql;` (`server/mod.rs:4`) + the dir. | M | U6 |
| U6 | **Unwire dead deps** (was T2). Remove from `app/Cargo.toml`: `warp_graphql` (236), `warp_server_auth` (239), `cloud_object_client` (84) if `NoopObjectClient` is inlined, `http_server` (314), `websocket` (249), `firebase` (413), `remote_server` (263) + test-deps (418, 429). Verify each has no remaining `use`. | M | U7 |
| U7 | **Gate.** Full `cargo build` green; `zero_egress` 5/5; update SPEC §5.9 to "done", re-verify map anchors, ADR-0006/0004 cross-refs, WORKLOG entry. | S | — |

## Decisions to confirm before starting (verify-at-implementation)

- **`get_http_client` re-homing (U4).** Does any *kept* feature (codebase index? changelog?) still need the shared `http_client::Client`? If yes, it needs a new owner; if no, the client construction at `lib.rs:1126` simplifies. This is the one place the zero-egress invariant is load-bearing — the allowlist hook must remain installed on whatever owns the surviving client.
- **`SyncQueue` ordering (separate task #1).** `SyncQueue` removal is adjacent but independent; it references `update_manager` (kept) and is itself a no-op stub. Can land before or after this plan — but its `ObjectClient`/`server_api::object` imports overlap U4, so sequence it *after* U4 to avoid churn.
- **`auth_client` (U4).** `get_auth_client` returns a separate field, not `server_api`. Confirm it's the local-user stub (§5.7) and decide whether it outlives `ServerApiProvider` as its own singleton.
- **`telemetry` call-site refactor (separate task #3).** `server::telemetry` removal (dead `send_telemetry_*` macros at `voice.rs`, `download_method.rs`, `system/info.rs`, `diff_application.rs`) is orthogonal to this plan and can proceed in parallel — it shares no types with `server_api`.

## U1 findings (audit complete, 2026-06-14)

The three non-trait runtime `get()→Arc<ServerApi>` consumers, with dispositions:

| Consumer | What it calls on the handle | Nature | Disposition |
|----------|----------------------------|--------|-------------|
| **ChangelogModel** (`changelog_model.rs:55`) | `autoupdate::get_current_changelog(server_api)` → phone-home to Warp's changelog endpoint (`autoupdate/changelog.rs:14`, still does a real fetch) | Cloud-only; autoupdate already stripped Wave 1 | **REMOVE** — drop the `server_api` handle and the changelog-fetch path (model can keep an empty/static changelog). Low risk. |
| **AIRequestUsageModel** (`ai/request_usage_model.rs`) | `ai_client.get_request_limit_info()` (cloud billing/usage), `provide_negative_feedback_response_for_ai_conversation()`; gated on `is_logged_in()` | Cloud-only **now**, but the Wave 4 metering seam | **RE-HOME in Wave 4** (ADR-0014 token-budgets). For 2.4: the cloud calls are already inert under local-user (`is_logged_in()` false). Stub/remove the `AIClient` calls but **keep the model** as the budget landing point. |
| **CodebaseIndexManager** (`crates/ai/.../manager.rs:286`) | Stores `Arc<dyn StoreClient>`, **not** `ServerApi` directly. Runtime impl is `impl StoreClient for ServerApi` (`server_api/ai.rs:3052`) = cloud embedding store | Cloud-backed, but **already behind a clean trait seam** | **DECISION NEEDED** (see below). Cleanest of the three — swap the `StoreClient` impl, no call-site surgery. |

**The one product decision (CodebaseIndexManager / `StoreClient`):** the codebase AI index currently stores/queries embeddings via the cloud (`StoreClient for ServerApi`). Options for 2.4:
- **(a) Local embeddings** — write a local `StoreClient` impl (compute + persist embeddings on-device). Real feature work; fits Wave 5 parity, not 2.4.
- **(b) Disable + stub (recommended for 2.4)** — ship with `indexing_enabled = false` and a no-op/`MockStoreClient`-style `StoreClient`, unhooking `ServerApi` cleanly. Unblocks U4 immediately; local embeddings become a tracked Wave 5 item.
- **(c) Drop the feature** — remove CodebaseIndexManager entirely.

U4 can proceed once this is chosen. The trait seam means whichever option, `ServerApi`'s `StoreClient` impl (`server_api/ai.rs:3052`) is deleted with the rest of the god-object.

**DECISION (2026-06-14): local embeddings via Ollama, phased.** The server-side `StoreClient` is an entire cloud service — every method is a `send_graphql_request` (embedding generation, Merkle-tree sync/cache, retrieval, rerank). There is **no local vector infrastructure** in the repo today. A full local replacement (Ollama embed client + local vector persistence + cosine retrieval + Merkle cache) is a from-scratch build that dwarfs 2.4, so it is split:

- **Phase A (in 2.4, unblocks U4):** introduce `LocalEmbeddingStore` (new `full_source_code_embedding/local_store.rs`) implementing `StoreClient`. It probes Ollama at `127.0.0.1:11434`; per the product rule *"Ollama running → `nomic-embed-text`; otherwise do not embed,"* Phase A's methods are no-ops (the "do not embed" branch) with the Ollama capability detected and logged. Repoint every `StoreClient` construction site (runtime `lib.rs:1961`, the `CodebaseIndexManager::new_for_test` callers) to `LocalEmbeddingStore`; `impl StoreClient for ServerApi` becomes dead code, removed in U4. Build stays green.
- **Phase B (new final project phase, after Wave 5):** fill the Ollama-present path — `nomic-embed-text` (768-dim) embedding generation, local vector persistence, cosine `get_relevant_fragments`/`rerank_fragments`, local Merkle dedup. Built on the Phase A seam; does not block the network gut.

## What is explicitly NOT in scope

- `cloud_objects/update_manager`, `CloudModel`, the three `cloud_object_*` crates — **kept** (ADR-0006 local CRUD).
- The `ObjectClient` trait — kept; only its cloud impl was removed (already done).
- `http_client::Client` and its egress chokepoint — kept and protected.
