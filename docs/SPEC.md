# Drive — Technical Specification

*Status: Wave 0–2 foundation drafted (the strip + native BYOK AI + secrets + persistence). Wave 3+ sections (§5.3–§5.5) remain scaffold pending their grills (ADR-0009/0010/0011). Grounded in `architecture-map.md` and the Accepted ADRs.*

## 1. Overview

Drive is a fork-and-strip of `warpdotdev/warp` reduced to a local-first, zero-egress-by-default agentic terminal (`README.md`). We keep Warp's terminal⇄AI depth and its local SQLite store; we remove analytics, sign-in, cloud sync, crash reporting, autoupdate, and every other network surface, and rebuild the AI to call providers directly with the user's own key. The *only* outbound traffic Drive itself makes is to the LLM providers and MCP servers the user configures.

This spec covers the **Wave 0–2 foundation** (`ROADMAP.md`): get the OSS build running, install and enforce the egress guardrail, strip the cloud/auth/telemetry surfaces, and stand up the native BYOK AI client with a local secrets vault. CLI-agent hosting, MCP host capabilities, and the agent-asset loader (Wave 3) are out of scope here and left as scaffold.

## 2. Background — how Warp is built

*Distilled from `architecture-map.md` §1–§10; re-verify line numbers on edit.*

- **Workspace.** Rust cargo workspace, ~72 crates; main binary `app/` (bins `warp` and `warp-oss`). Custom GPU UI framework **WarpUI** (`crates/warpui` + `warpui_core`, MIT); all other crates AGPL-3.0. Rendering: Metal (macOS, primary) + wgpu (Linux/Windows/wasm). Toolchain Rust 1.92.0 (`rust-toolchain.toml`). (map §1)
- **Precedent build channel.** `Oss` (`app/src/bin/oss.rs`) already ships with `telemetry_config`, `crash_reporting_config`, and `autoupdate_config` = `None` — the strip starts from a channel that is already partly inert. (map §1)
- **Persistence.** Diesel + SQLite (`crates/persistence`), ~51 tables, fully local, degrades gracefully offline (`persistence::initialize` → `None` on failure, `app/src/lib.rs:1193`). (map §9)
- **Network seam.** `ServerApiProvider` owns the main client (`app/src/lib.rs:~1155`); telemetry and MCP hold their **own** independent clients. The true egress chokepoint is `http_client::Client::execute_inner` (`crates/http_client/src/lib.rs:356`), which already exposes a `before_request_sent` hook (field `:64`, invoked `:363`). (map §3, §5)
- **AI seam.** Injected as `Arc<dyn AIClient>` at `app/src/lib.rs:1162`, but the chat/agent stream bypasses the trait via `generate_multi_agent_output()` (`app/src/ai/agent/api/impl.rs:14` → `app/src/server/server_api.rs:1291`): protobuf request → SSE. Warp's *server* does the provider translation. (map §3, §6)
- **Auth seam.** `AuthState` / `AuthStateProvider` (`crates/warp_server_auth`), ~50 read sites; first-launch gate at `app/src/root_view.rs:1664-1699`; AI account-gate at `app/src/settings/ai.rs:1549-1554`. (map §3, §7)

## 3. Goals / Non-goals (technical)

**Goals (Wave 0–2):**
- The OSS build compiles and runs on macOS/Metal, rebranded to Drive. (ADR-0001, 0007)
- Default-deny egress, enforced at the client seams and verified by an audit test that stays green. (ADR-0002)
- Fully offline operation with AI temporarily disabled (Wave 1 gate), then native AI talking **directly** to the user's provider with their key (Wave 2 gate). (ADR-0003, 0004)
- Local secrets vault for API keys, de-coupled from GCP. (PRD §6.6)
- Local SQLite retained as the source of truth; cloud sync removed at the transport seam. (ADR-0006)

**Non-goals (Wave 0–2):**
- CLI-agent hosting, full MCP host capabilities, agent-asset manager (Wave 3 — ADR-0009/0010/0011, not yet grilled).
- Codebase semantic search parity (`SearchCodebase` dropped in P1, re-added later atop a local embedding runtime — ADR-0003).
- Cross-platform parity beyond macOS/Metal (Linux/wgpu is fast-follow — ADR-0007).
- Full local feature parity (Wave 5 definition-of-done — ADR-0012).

## 4. Architecture

### 4.1 Crate partition
*From `architecture-map.md` §2. The fork keeps the core, removes the cloud cluster, decides conditionals per feature.*

- **Keep — irreducible core (~22):** `warp_terminal`, `warpui`, `warpui_core`, `warpui_extras`, `warp_core`, `warp_features`, `persistence`, `settings` (+`_value`, `_value_derive`), `editor`, `sum_tree`, `ai`, `mcp`, `warp_completer`, `warp_assets`, `warp_util`, `warp_logging`, `simple_logger`, `command`, `ipc`, `input_classifier`.
- **Keep — supporting (~9):** `markdown_parser`, `syntax_tree`, `languages`, `vim`, `fuzzy_match`, `handlebars`, `warp_ripgrep`, `natural_language_detection`, `warp_search_core`.
- **Keep — local cloud-object store (correction to map §2, verified):** `cloud_objects`, `cloud_object_models`, `cloud_object_persistence` are the **local CRUD layer** for workflows/notebooks/env-vars/MCP-servers/agent-config/facts/preferences/folders, not sync (see §5.8, map §9). They stay.
- **Remove — cloud/auth/sync/telemetry/network (~17, revised):** `firebase`, `warp_server_auth`, `warp_server_client`, `graphql`, `warp_graphql_schema`, `cloud_object_client`, `remote_server`, `http_server`, `websocket`, `warp_web_event_bus`, `channel_versions` (autoupdate, ADR-0005), `managed_secrets` (+`_wasm`), `onboarding`, `node_runtime`, `serve-wasm`.
- **Conditional (keep per feature):** `lsp`, `repo_metadata`, `computer_use`, `voice_input`, `warp_js`, `isolation_platform`, `watcher`.
- **Trim, don't remove:** `http_client` — keep a trimmed version as the egress chokepoint (§5.1).

> **Note (corrected 2026-06-08):** ADR-0006's Decision and map §2 originally listed `cloud_objects`/`cloud_object_models`/`cloud_object_persistence` in the remove bucket. The verified seam (§5.8) keeps them as the local store; the partition above is the corrected one. This correction has been applied across the doc set — map §2, the map §9 note, and ADR-0006's Decision/Consequences are all updated to match.

### 4.2 The two seams

**Network — `ServerApiProvider`.** The main client owner (`app/src/lib.rs:~1155`); `get_*_client()` accessors hand out `ServerApi` for AI, cloud objects, integrations, managed secrets (`app/src/server/server_api.rs:1620-1634`). This crate core cannot be fully removed until the AI path is off the backend — finished in Wave 2.4. The real egress filter point is one layer below, at `http_client::Client::execute_inner` (`crates/http_client/src/lib.rs:356`).

**AI — `Arc<dyn AIClient>` + `generate_multi_agent_output`.** Two distinct surfaces:
1. The `AIClient` trait (`app/src/server/server_api/ai.rs:998`, ~60 methods, sole impl `ServerApi`) — mostly cloud features (task mgmt, billing, conversation sync). Injected at `app/src/lib.rs:1162`.
2. The actual chat/agent stream, which **bypasses the trait** via `generate_multi_agent_output()` (`app/src/ai/agent/api/impl.rs:14` → `app/src/server/server_api.rs:1291`): protobuf `warp_multi_agent_api::Request` → SSE `ResponseEvent`. The provider translation Warp does **server-side** is what a BYOK fork ports client-side (§5.2).

### 4.3 Bootstrap after surgery
*The `app/src/lib.rs` → `run_internal` → `initialize_app` sequence, with removed hooks marked (map §4).*

- **Pre-loop:** feature flags `:782`; ~~Sentry `:785-791`~~ (cfg `crash_reporting`, remove); logging `:800` (keep); TLS `:833`; PTY spawner `:940`; platform AppBuilder `:951`.
- **initialize_app:** (`app/src/lib.rs:1079`) settings `:1116` (keep); ~~`AuthState::initialize :1135`~~ → local-user stub (§5.7); ~~`ServerApiProvider::new :1158`~~ → trimmed/removed in 2.4; ~~`AuthManager :1168`~~; GPUState `:1176`; persistence `:1193` (**keep**); `ApiKeyManager::new :1336` (**keep**, §5.6); ~~`crash_reporting::init :1346`~~; ~~autoupdate `:1359`~~; ~~experiments `:1376`~~; ~~`remote_server :1416`~~; module inits `:1617-1665` (`ai`/`terminal`/`input`/`editor` keep; `auth`/`onboarding` remove); ~~`TelemetryCollector :1609-1612`~~; ~~`CloudModel + SyncQueue :1719-1748`~~ → **keep `CloudModel`, remove `SyncQueue`** (§5.8).
- **AI injection:** `let ai_client = …get_ai_client()` at `:1162` becomes the `LocalAIClient` injection point (§5.2).

## 5. Subsystem designs

### 5.1 Zero-egress enforcement
*ADR-0002. Egress is NOT a single chokepoint — three independent client seams plus build-time (map §5).*

- **Client seams:** (1) the shared `http_client::Client` via `ServerApiProvider`; (2) `TelemetryApi`'s **own** reqwest client (`app/src/server/telemetry/mod.rs:74`); (3) MCP's per-server reqwest clients (`crates/mcp/src/runtime.rs:86`). `local_control` is localhost-only, not egress.
- **Enforcement:** install a **default-deny host allowlist** at `http_client::Client::execute_inner` (`crates/http_client/src/lib.rs:356`) via the existing `before_request_sent` hook (field `:64`, checked `:363`). **Neutralize** `TelemetryApi`'s client (ADR-0005). Treat **MCP + LLM endpoints as allowlisted-by-design** because they are user-configured — the allowlist is populated only from user config, never with defaults.
- **Default emitters to eliminate** (map §5 table): `app.warp.dev` (incl. `/ai/multi-agent`), `rtc.app.warp.dev`, `sessions.app.warp.dev`, Firebase (`securetoken`/`identitytoolkit.googleapis.com`), RudderStack, Sentry, `releases.warp.dev`; plus on-demand `api.github.com` (LSP), `sts.amazonaws.com`, `iamcredentials.googleapis.com`.
- **Build-time egress:** `app/build.rs` sentry-cocoa download (cfg `cocoa_sentry`); cargo fetch; wasm deps. Zero-egress builds disable `cocoa_sentry` and vendor cargo deps.
- **Audit test (§9):** intercepts `execute_inner`, runs `initialize_app` with no credentials, and asserts the contacted-host set ⊆ {user LLM endpoint, user MCP URLs}, with explicit negative assertions for Firebase / RudderStack / Sentry. This test is the standing gate from Wave 1 onward (ROADMAP).

### 5.2 Native BYOK AIClient
*ADR-0003. Pull Warp's server-side request translation client-side.*

- **`LocalAIClient`** — implements the `AIClient` trait (`app/src/server/server_api/ai.rs:998`): functional local stubs for `get_feature_model_choices` / `get_available_harnesses` / `get_request_limit_info`; graceful errors for cloud-only methods (task mgmt, billing, conversation sync). Injected at `app/src/lib.rs:1162` in place of `ServerApi`.
- **`LocalMultiAgentBackend`** — replaces the server round-trip in `generate_multi_agent_output()` (`app/src/ai/agent/api/impl.rs:14`): translates `warp_multi_agent_api::Request` into provider-native calls (OpenAI / Anthropic / Google / generic OpenAI-compatible or local Ollama), streams provider responses back as the expected `ResponseEvent`s. Tool-call schemas already map closely to Anthropic's tool-use format (ADR-0003).
- **Provider config reuse:** `ApiKeys` / `CustomEndpoint` (`crates/ai/src/api_keys.rs:23,33`) already model OpenAI/Anthropic/Google **and** a custom endpoint (url + key + models) — the `CustomEndpoint` path gives local/Ollama "for free."
- **Context assembled** (map §6): blocks (`app/src/ai/block_context.rs`), cwd, attachments, MCP tools, project rules (AGENTS.md), git status. **`SearchCodebase` is dropped in P1** (codebase semantic search is server-side today, `GetRelevantFragmentsQuery`) and re-added later atop a local embedding runtime.
- **Provider adapters (Wave 2.2)** parallelize among themselves once `LocalMultiAgentBackend` exists.

> **Open question (flagged):** the exact streaming/tool-loop contract `ResponseEvent`s the agent UI consumes is not enumerated in the map; the precise re-emission surface for `LocalMultiAgentBackend` needs a focused read of `app/src/ai/agent/api/` before 2.3.

### 5.3 CLI-agent host
*[Scaffold — Wave 3, ADR-0008/0009 not yet grilled]* ⚠️ **GRILL**: pi RPC/SDK, Claude Agent SDK headless, Codex exec; session/panel model. The `ThirdPartyHarness` already works client-side (`app/src/ai/agent_sdk/driver/harness/`); `pi`/`omp` is net-new.

### 5.4 MCP subsystem
*[Scaffold — Wave 3, ADR-0011 not yet grilled]* ⚠️ **GRILL**: full-protocol coverage vs Warp's `mcp` crate. Today only `tools` + `resources` are implemented (`crates/mcp/src/runtime.rs:319-321`); prompts/sampling/roots/elicitation/subscriptions are net-new.

### 5.5 Agent-asset loader + skill manager
*[Scaffold — Wave 3, ADR-0010 not yet grilled]* ⚠️ **GRILL**: native loading semantics (agentfiles model) for `~/.claude`, `~/.codex`, `~/.agents`.

### 5.6 Secrets vault
*PRD §6.6. De-couple `managed_secrets` from GCP workload identity.*

- Warp's `managed_secrets` resolves secrets via GCP federated workload identity (`crates/managed_secrets/src/gcp.rs`: `federated`, `env_vars`) and reaches `iamcredentials.googleapis.com` (map §5). This is removed.
- Drive needs a **local encrypted store** for provider API keys (the input to §5.2's BYOK client). The existing `ApiKeyManager` init (`app/src/lib.rs:1336`) is kept as the in-app key surface; the storage backend is replaced with a local OS-keychain-backed vault.
- `managed_secrets`' `ActorProvider` is no-op'd (ADR-0004).

> **Open question (flagged):** the concrete local vault backend (OS keychain via a crate like `keyring`, vs an encrypted SQLite blob, vs an age-encrypted file) is not decided by any ADR. Needs a decision (candidate ADR) before 2.5 lands.

### 5.7 Config/auth inheritance
*ADR-0004. Remove sign-in; run as a permanent local user.*

- **Local-user stub:** stub `AuthState::initialize` (`crates/warp_server_auth/src/auth_state.rs:120`, currently `(ctx, api_key: Option<String>)`) to return a permanent local `User` (`is_onboarded = true`, non-anonymous, local credentials). Keep `AuthState` as a thin local shim so the ~50 `is_*`/`current_user` read sites compile unchanged.
- **Drop the AI gate:** remove the `!is_anonymous_or_logged_out` check at `app/src/settings/ai.rs:1549-1554` so AI works logged-out with BYO keys.
- **Remove network auth paths:** `firebase` / `warp_server_auth` server credentials (`securetoken`/`identitytoolkit`). The first-launch `SkipFirebaseAnonymousUser` path (`app/src/root_view.rs:1691`) already drops straight into the terminal.
- **Config inheritance (read-only, Wave 0–2 portion):** discover and import existing shell config; CLI-agent creds and MCP configs are consumed by Wave 3 (out of scope here).

> **Open question (flagged):** ADR-0004 keeps `AuthState` as an inert shim with dead fields; whether to delete it outright is deferred ("revisit once call sites are naturally refactored"). No action in Wave 0–2.

### 5.8 Persistence
*ADR-0006 + `architecture-map.md` §9 *Cloud-sync internals* (verified 2026-06-08). Keep local SQLite; drop sync at the transport seam.*

- **Local SQLite is the source of truth; sync is a thin layer on top.** Cloud objects load from dedicated local tables into `cloud_objects` (`app/src/persistence/sqlite.rs:2621-2642`; consumed `app/src/lib.rs:1246-1249`) and seed the in-memory **`CloudModel`** repository (`app/src/cloud_object/model/persistence.rs:110-133`). Features read from `CloudModel` (`get_by_uid` `:284`; `WorkflowManager` imports the local `CloudModel` at `app/src/workflows/manager.rs:8`, struct at `:20`), **never** from the cloud client.
- **Keep the local store:** `CloudModel` + the `cloud_objects` / `cloud_object_models` / `cloud_object_persistence` crates are local CRUD — the workflow/notebook SQLite adapters live in `cloud_object_models/*/persistence.rs` and call `cloud_object_persistence::upsert_cloud_object` / `read_*`. Non-cloud workflows have a separate local path: `LocalWorkflows` loads YAML from disk (`app/src/workflows/local_workflows.rs:27-43`).
- **Remove the transport only:** `SyncQueue` (`app/src/server/sync_queue.rs`), the `cloud_object_client` crate, the `get_cloud_objects_client` → `Arc<dyn ObjectClient>` graphql path (`app/src/server/server_api.rs:1624`), and the RTC server-push (`UpdateSource::Server`). Stop seeding the queue at `app/src/lib.rs:1709-1748`.
- **Make sync-state inert:** `has_pending_content_changes()` stays false; `mark_object_as_synced` / `increment_retry_count` (`crates/cloud_object_persistence/src/objects.rs:445,472`, re-exported at `src/lib.rs:17-25`) become no-ops; objects keep a local-only id (no `ServerCreationInfo` round-trip).
- **Drop cloud-keyed tables** (map §9): `workspaces`, `teams`, `team_*`, `user_profiles.firebase_uid`, `current_user_information`, `cloud_objects_refreshes`, `object_*`, `server_experiments`. Prune from migrations.

## 6. Data model

*SQLite, ~51 tables (map §9). `crates/persistence/src/schema.rs`.*

**Keep:**
- Terminal/UI: `windows`, `tabs`, `panels`, `blocks`, `commands`, UI panes (`notebook_panes`, …).
- AI/agent: `ai_queries`, `agent_conversations`, `agent_tasks`, `mcp_*`.
- Local cloud-object content (read into `CloudModel`): `workflows` (`schema.rs:473`), `notebooks` (`schema.rs:233`), folders, generic string objects, plus their object metadata/permissions rows; `object_actions` (`schema.rs:242`) for local action history.
- `projects`.

**Drop (cloud-keyed):** `workspaces`, `teams`, `team_*`, `user_profiles` (firebase_uid), `current_user_information`, `cloud_objects_refreshes`, `object_*` (server-sync bookkeeping), `server_experiments`.

> **Note:** the sync-state columns on otherwise-kept object/metadata rows (revision, server_id, pending flags) become inert rather than dropped (§5.8) — a clean migration to remove them is a follow-up, not a Wave 0–2 blocker.

## 7. Alternatives considered

*Mirrors the ADR set; full rationale lives in each ADR.*

| Decision | Chosen | Rejected (why) | ADR |
|---|---|---|---|
| Licensing posture | Fork-and-strip, AGPL-3.0 | Clean-room (out of scope; we read the source) | 0001 |
| Egress | Allowlist + audit test | Delete-only (no guarantee); OS sandbox (heavyweight) | 0002 |
| AI transport | `LocalAIClient` + `LocalMultiAgentBackend` | Local proxy shim (extra process); BYO-CLI only (loses depth) | 0003 |
| Auth | Local-user stub | Delete `AuthState` (~50 sites churn); feature-flag (fragile) | 0004 |
| Persistence | Keep local store, cut sync transport | Keep all + no-op transport (dead read paths); fresh store (wasteful) | 0006 |

## 8. Security & privacy

*ADR-0002. The defining property.*

- **Invariant:** Drive never transmits anything to *us, the distributor*, or to any party the user did not configure. Every external connection is opt-in and user-set (`README.md`).
- **Threat model:** the **distributor is treated as an adversary by design** — the guarantee must be verifiable, not aspirational. Deleting telemetry/sync is necessary but insufficient; the binary should be *unable* to reach a host outside the user-populated allowlist (§5.1).
- **Trust boundary:** a spawned third-party agent talking to its own provider is *the user's* choice — allowed, but outside Drive's egress control (`README.md`). Drive's guarantee covers traffic Drive itself originates.
- **Enforcement is layered:** allowlist at `execute_inner`, neutralized telemetry client, build-time exclusion of network crates (§4.1), and the audit test (§9). Regressions fail CI.

## 9. Testing & verification

- **Egress audit test (standing gate, ADR-0002, ROADMAP):** intercept `http_client::Client::execute_inner` (`crates/http_client/src/lib.rs:356`), run `initialize_app` with no credentials, assert contacted hosts ⊆ {user LLM endpoint, user MCP URLs}; explicit negative assertions for Firebase / RudderStack / Sentry. Must be green from Wave 1 onward. Starts red in Wave 0.2 (default-deny installed before the strip lands).
- **Build/run gate:** Drive builds & runs on macOS/Metal (Wave 0); runs fully offline with AI disabled (Wave 1 P0 gate); native agent talks directly to the user's provider (Wave 2 P1 gate).
- **Render/PTY parity checks:** terminal rendering and PTY behavior unchanged after the strip (kept crates are untouched at the core).

> **Open question (flagged):** per-phase acceptance criteria beyond the egress audit (e.g. a concrete offline smoke test, a provider-adapter conformance suite) are not yet specified — to be defined as Wave 1/2 tracks land.

## 10. Build & rollout

*ADR-0007.*

- **Platform:** macOS / Metal first (NSApplication, CoreText, dock/menu, codesign); Linux (wgpu/Nix) fast-follow; Windows (wgpu/DXC) and wasm later (map §10).
- **Baseline channel:** start from the `Oss` build channel (`app/src/bin/oss.rs`), which already sets telemetry/crash/autoupdate config to `None` — binary `warp-oss`. Build path `./script/bootstrap` → `./script/run`. macOS deps: Xcode CLT, `MACOSX_DEPLOYMENT_TARGET`, protobuf, cmake, clang.
- **Zero-egress builds:** disable `cocoa_sentry` (kills the `build.rs` sentry-cocoa download) and vendor cargo deps (§5.1).
- **Sequencing:** the critical path is `0.1 build/rebrand → 1.2 auth→local-user → 2.1 LocalAIClient → 2.3 stream/tool-loop → 2.4 network gut` (ROADMAP). The `graphql`/`ServerApiProvider` core can't be fully removed until 2.4 (the AI path still references it through Wave 1).

> **Open question (flagged):** the upstream-rebase strategy (how to take future Warp changes onto the stripped fork) is named in the scaffold but not decided — candidate for an ADR once the strip is stable.

## 11. Open questions

*Consolidated from the sections above; each needs a decision before its track lands.*

1. **Local secrets vault backend (§5.6):** OS keychain vs encrypted SQLite vs age-encrypted file — undecided; candidate ADR before Wave 2.5.
2. **`LocalMultiAgentBackend` event contract (§5.2):** enumerate the streaming/tool-loop `ResponseEvent`s the agent UI consumes before 2.3.
3. **Per-phase acceptance criteria (§9):** beyond the egress audit, define offline smoke + provider-adapter conformance tests.
4. **Upstream-rebase strategy (§10):** how to absorb future Warp changes onto the stripped fork.
5. **`AuthState` shim deletion (§5.7):** deferred by ADR-0004; revisit post-refactor.

*Resolved: the crate-partition correction (cloud-object crates are local store, not sync) was applied across §4.1, §5.8, map §2/§9, and ADR-0006 on 2026-06-08 — no longer open.*
