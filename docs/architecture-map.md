# Drive — Architecture Map (evidence base)

*Distilled from a six-way source investigation of `warpdotdev/warp` (cloned 2026-06-08). This is the evidence the ADRs' Technical-context / References sections and SPEC §2–§6 cite. Paths are relative to the repo root; line numbers are approximate and should be re-verified on edit.*

## 1. What Warp is
- Rust cargo workspace, ~72 crates; main binary `app/` (bins include `warp` and `warp-oss`).
- Custom GPU UI framework **WarpUI** (`crates/warpui` + `warpui_core`, **MIT**); all other crates **AGPL-3.0**.
- Rendering: **Metal** (macOS, primary) and **wgpu** (Linux/Windows/wasm); `.metal` + `.wgsl` shaders.
- Persistence: **Diesel + SQLite** (`crates/persistence`), fully local.
- Toolchain: Rust 1.92.0 (`rust-toolchain.toml`).
- **Precedent build channel:** `Oss` (`app/src/bin/oss.rs`) already ships with `telemetry_config`, `crash_reporting_config`, and `autoupdate_config` = `None`.

## 2. Crate partition
*The fork keeps the core, removes the cloud cluster, decides conditionals per feature.*

- **Keep — irreducible core (~22):** `warp_terminal`, `warpui`, `warpui_core`, `warpui_extras`, `warp_core`, `warp_features`, `persistence`, `settings` (+`_value`, `_value_derive`), `editor`, `sum_tree`, `ai`, `mcp`, `warp_completer`, `warp_assets`, `warp_util`, `warp_logging`, `simple_logger`, `command`, `ipc`, `input_classifier`.
- **Keep — supporting (~9):** `markdown_parser`, `syntax_tree`, `languages`, `vim`, `fuzzy_match`, `handlebars`, `warp_ripgrep`, `natural_language_detection`, `warp_search_core`.
- **Keep — local cloud-object store (~3, corrected 2026-06-08):** `cloud_objects`, `cloud_object_models`, `cloud_object_persistence`. *These were originally in the remove bucket; the verified sync map (§9) shows they are the **local CRUD layer** for workflows/notebooks/env-vars/MCP-servers/agent-config/facts/preferences/folders — only the sync **transport** is removed. See §9.*
- **Remove — cloud/auth/sync/telemetry/network (~17, corrected 2026-06-08):** `firebase`, `warp_server_auth`, `warp_server_client`, `graphql`, `warp_graphql_schema`, `cloud_object_client`, `remote_server`, `http_server`, `websocket`, `warp_web_event_bus`, `channel_versions` (autoupdate, not sync — ADR-0005), `managed_secrets` (+`_wasm`), `onboarding`, `node_runtime`, `serve-wasm`. *(`cloud_objects`/`cloud_object_models`/`cloud_object_persistence` moved to Keep above; the app-side `CloudModel` + `SyncQueue` are not crates — see §4/§9.)*
- **Conditional (keep per feature):** `lsp`, `repo_metadata`, `computer_use`, `voice_input`, `warp_js`, `isolation_platform`, `watcher`.
- **Note:** `http_client` is the shared HTTP wrapper — keep a *trimmed* version as the egress chokepoint (§5), don't remove outright.

## 3. The three seams
*The whole fork pivots on these.*
- **Network:** `ServerApiProvider` (`app/src/lib.rs:~1155`) owns the main client — but telemetry and MCP have **independent** clients (§5). The true egress chokepoint is `http_client::Client::execute_inner` (`crates/http_client/src/lib.rs:356`), which already exposes a `before_request_sent` hook.
- **AI:** injected as `Arc<dyn AIClient>` (`app/src/lib.rs:1162`) — but the *chat/agent stream bypasses the trait* via `generate_multi_agent_output()` → POST `/ai/multi-agent` (`server_api.rs:1291`), protobuf → SSE.
- **Auth:** `AuthState` / `AuthStateProvider` (`crates/warp_server_auth`); ~50 read sites; first-launch gate at `app/src/root_view.rs:1664-1699`.

## 4. Bootstrap init sequence
*`app/src/lib.rs` → `run_internal` → `initialize_app`. **Removable** hooks marked.*
- Pre-loop: feature flags `:782`; **Sentry `:785-791`** (cfg `crash_reporting`); logging `:800`; TLS `:833`; PTY spawner `:940`; platform AppBuilder `:951`.
- initialize_app: settings `:1116`; **AuthState::initialize `:1135`**; **ServerApiProvider::new `:1155`**; **AuthManager `:1168`**; GPUState `:1176`; persistence `:1193` *(keep)*; ApiKeyManager `:1334` *(keep)*; **crash_reporting::init `:1346`**; **autoupdate `:1359`**; **experiments `:1376`**; **remote_server `:1416`**; module inits `:1617-1665` (`ai`/`terminal`/`input`/`editor` keep; `auth`/`onboarding` remove); **TelemetryCollector `:1609-1612`**; **CloudModel + SyncQueue `:1719-1748`**.

## 5. Network egress inventory  → ADR-0002
*NOT a single chokepoint — three independent client seams plus build-time.*

**Clients:** (1) shared `http_client::Client` via `ServerApiProvider`; (2) `TelemetryApi`'s **own** reqwest client (`telemetry/mod.rs:74`); (3) MCP per-server reqwest (`mcp/runtime.rs:86`); (+ `local_control` blocking client → localhost only, not egress).

| Host | Category | Evidence | OSS status |
|---|---|---|---|
| `app.warp.dev` (incl. `/ai/multi-agent`) | auth/sync/AI | `server_api.rs:1291`; `channel/config.rs:63` | on |
| `rtc.app.warp.dev` (ws + SSE) | sync + agent events | `config.rs:60`; `server_api.rs:737` | on |
| `sessions.app.warp.dev` (ws) | collab session share | `config.rs:61` | on |
| `securetoken` / `identitytoolkit.googleapis.com` | Firebase auth | `warp_server_auth/credentials.rs:200,205` | on |
| RudderStack `{configurable}/v1/batch` | telemetry | `telemetry/mod.rs:398` | **off** |
| Sentry DSN | crash | `crash_reporting/mac.rs:28` | **off** |
| `releases.warp.dev` | autoupdate | `autoupdate/channel_versions.rs:62` | **off** |
| `api.github.com` | LSP binary download | `lsp/install.rs:15,57` | on-demand |
| `sts.amazonaws.com` | AI / Bedrock creds | `ai/aws_credentials.rs:112` | if configured |
| `iamcredentials.googleapis.com` | managed secrets | `managed_secrets/gcp.rs:268` | if configured |
| **user MCP URLs** | AI tools — **allowed** | `mcp/runtime.rs` | user |

**Build-time egress:** `app/build.rs` sentry-cocoa download (cfg `cocoa_sentry`); cargo fetch; wasm deps; bootstrap scripts. → zero-egress builds: disable `cocoa_sentry`, vendor cargo deps.

**Enforcement design:** host allowlist at `http_client::Client::execute_inner`; remove/no-op `TelemetryApi`; MCP + LLM endpoints are allowlisted-by-design (user-set). **Audit test:** intercept `execute_inner`, assert contacted hosts ⊆ {user LLM endpoint, user MCP URLs}; assert zero Firebase/RudderStack/Sentry after init with no creds.

## 6. AI subsystem  → ADR-0003 / 0008 / 0011
- **`AIClient` trait** (`server_api/ai.rs:998-1311`, ~60 methods) — mostly cloud features (task mgmt, billing, conversation sync). Sole impl: `ServerApi`.
- **The real chat path is NOT the trait:** `generate_multi_agent_output()` (`ai/agent/api/impl.rs:14` → `server_api.rs:1291`); protobuf `warp_multi_agent_api::Request` → SSE `ResponseEvent`. Warp's *server* translates to provider-native — a BYOK fork **pulls that translation client-side**.
- **Context assembled:** blocks (`ai/block_context.rs`), cwd, attachments, MCP tools, codebase embeddings, repo outlines, project rules (AGENTS.md), skills, git status. **Codebase semantic search is server-side** (`GetRelevantFragmentsQuery`) — the deepest cut; needs a local embedding runtime, or drop `SearchCodebase` in P1.
- **BYO-CLI harnesses already work, fully client-side:** `ThirdPartyHarness` (`ai/agent_sdk/driver/harness/`) — Claude Code, Codex, Gemini launch as subprocesses talking direct to providers via env creds; Warp only injects its server URL + uploads transcripts. `OpenCode` = Unsupported; **`pi`/`omp` is net-new**.
- **MCP is client-only;** only `tools` + `resources` implemented (`mcp/runtime.rs:319-321`). **Missing: prompts, sampling, roots, elicitation, subscriptions** (ADR-0011's net-new scope). Transports: stdio / streamable-HTTP / SSE; OAuth PKCE.
- **`ApiKeys` / `CustomEndpoint`** (`crates/ai/src/api_keys.rs:23,36`) already model OpenAI/Anthropic/Google + a custom endpoint (url + key + models).
- **`LocalAIClient` plan:** implement the trait (stub cloud methods), redirect `generate_multi_agent_output` to a `LocalMultiAgentBackend` calling providers directly; inject at `lib.rs:1162`.

## 7. Auth / identity  → ADR-0004
- Terminal usable logged-out via `SkipFirebaseAnonymousUser` (`root_view.rs:1691`); **AI is account-gated** (`settings/ai.rs:1547-1555`, `!is_anonymous_or_logged_out`) — even BYO keys.
- All LLM calls today Firebase-bearer-authed through Warp's backend (`server_api.rs:663`).
- **Seam to local-user:** stub `AuthState::initialize` (`crates/warp_server_auth/.../auth_state.rs:120`) to a permanent local `User`; drop the AI account gate; inject `LocalAIClient`.

## 8. Telemetry / crash  → ADR-0005
- Two-layer: ~812 `send_telemetry_from_ctx!` call sites → single `warpui_core::telemetry::record_event` chokepoint → network flush `send_batch_messages_to_rudder` (`telemetry/mod.rs:303`).
- Sentry behind `crash_reporting` / `cocoa_sentry` Cargo features + a log bridge (`warp_logging/native.rs:479-617`).
- OSS channel already inert. **Hard kill:** no-op `record_event`, never call `crash_reporting::init` (`lib.rs:1346`), drop Sentry features.

## 9. Persistence & cloud-sync  → ADR-0006
*`crates/persistence`, Diesel+SQLite, ~51 tables, degrades gracefully offline.*
- **Keep:** `windows`/`tabs`/`panels`/`blocks`/`commands`, AI/agent tables (`ai_queries`, `agent_conversations`, `agent_tasks`, `mcp_*`), UI panes, `workflows`, `notebooks`, `projects`.
- **Drop (cloud-keyed):** `workspaces`, `teams`, `team_*`, `user_profiles` (firebase_uid), `current_user_information`, `cloud_objects_refreshes`, `object_*`, `server_experiments`.

### Cloud-sync internals (verified 2026-06-08)
*The "Warp Drive" subsystem. Resolves the prior sync-map gap.*

**Object families that sync** (`crates/cloud_object_models/src/lib.rs:14-28`): `ai_execution_profile`, `ai_fact`, `cloud_agent_config`, `cloud_environment`, `env_vars`, `folder`, `json_model`, `mcp`, `notebook`, `preference`, `scheduled_ambient_agent`, `user_profile`, `workflow` (+ generic string objects). The `SyncQueue` registers a model per family (`app/src/server/sync_queue.rs:20-46`).

**Local SQLite is the source of truth; sync is layered on top — YES.**
- On launch, `cloud_objects` are read from local SQLite (`sqlite_data.cloud_objects`, `app/src/lib.rs:1246-1249`), assembled by reading **dedicated local tables** — `read_workflows`, `read_notebooks`, `read_folders`, `read_generic_string_objects` (`app/src/persistence/sqlite.rs:2621-2642`). No network is touched on the read path.
- They seed **`CloudModel`** — an in-memory `HashMap<ObjectUid, Box<dyn CloudObject>>` + a `SyncSender<ModelEvent>` to the persistence writer (`app/src/cloud_object/model/persistence.rs:110-133`; init `app/src/lib.rs:1719-1725`). `CloudModel` lives **app-side**, not in the `cloud_object_*` crates.
- Sync state is a thin layer on the local objects: each carries `has_pending_content_changes()` (`app/src/lib.rs:1712`); persistence exposes `mark_object_as_synced` / `increment_retry_count` (`crates/cloud_object_persistence/src/objects.rs:445,472`, re-exported at `src/lib.rs:17-25`). Pending objects + unsynced actions seed the `SyncQueue` (`app/src/lib.rs:1709-1748`).
- Writes go through `cloud_object_persistence::upsert_cloud_object`, which writes the **content into the dedicated table** *and* the object metadata/permissions/sync-state in one transaction (`crates/cloud_object_models/src/workflow/persistence.rs:1-50`).

**Workflows / notebooks read through a local repository, NOT the cloud client.**
- Runtime reads go through `CloudModel` (`get_by_uid`, `app/src/cloud_object/model/persistence.rs:284`). `WorkflowManager` imports the local `CloudModel` (`app/src/workflows/manager.rs:8`, struct at `:20`); notebooks are filtered out of the loaded `cloud_objects` (`app/src/lib.rs:1700-1707`).
- Non-cloud workflows have a fully separate local path: `LocalWorkflows` loads YAML from disk (`app/src/workflows/local_workflows.rs:27-43`).
- The cloud "client" `get_cloud_objects_client()` → `Arc<dyn ObjectClient>` is just `ServerApi` (graphql, `app/src/server/server_api.rs:1624-1626`). It is reached **only** via `SyncQueue` (`app/src/lib.rs:1745`) — features never read through it.

**What the crate names hide (the seam — verified):**
- `cloud_objects` = the `CloudObject` trait + IDs (`ObjectUid`, `SyncId`); used pervasively across model/persistence/lib. **Local.**
- `cloud_object_models` = concrete payloads (`CloudWorkflow`, `CloudNotebook`, …) **and** their SQLite read/write adapters (`*/persistence.rs`). **Local CRUD.**
- `cloud_object_persistence` = shared SQLite helpers (`upsert_cloud_object`, `read_*`, metadata/permissions). **Local CRUD.**
- `cloud_object_client` = the graphql **sync transport** types (`GuestIdentifier`, `AccessLevel`, depends on `warp_graphql`). **Sync.**
- `CloudModel` = the in-memory **local repository** every family reads from. **Local.**
- `SyncQueue` (`app/src/server/sync_queue.rs`) + the `ObjectClient` graphql calls + the RTC server-push (`UpdateSource::Server`) = the **sync transport**. **Sync.**

**What breaks if `cloud_object_*` + `CloudModel`/`SyncQueue` are all removed (as §2 / ADR-0006 currently imply):**
- **Local reads break.** `CloudModel` is the repository for *every* cloud-object family (workflows, notebooks, env vars, MCP servers, agent config, AI facts, preferences, folders) — `WorkflowManager`, `CloudViewModel`, and the Drive panel all depend on it. Removing it removes local CRUD, not sync.
- **Local CRUD breaks at compile.** The adapters for the dedicated `workflows`/`notebooks` tables live in `cloud_object_models/*/persistence.rs` and call into `cloud_object_persistence`; the SQLite reader calls them directly (`app/src/persistence/sqlite.rs:2621-2642`). `app/Cargo.toml` and `app/src/persistence/mod.rs:188` (`cloud_objects: Vec<Box<dyn CloudObject>>`) bind all three crates.
- **`channel_versions` is not a sync crate** — it is the autoupdate version-channel model (`crates/channel_versions/src/lib.rs`: dev/preview/stable `ChannelVersion`). It belongs to the autoupdate cut (ADR-0005 / roadmap 1.4), not the sync cut.

**Cleanest seam to keep local CRUD and drop sync:**
- **Keep** `cloud_objects`, `cloud_object_models`, `cloud_object_persistence`, and `CloudModel` — they are the local store, mislabeled "remove" in §2.
- **Remove / neutralize the transport only:** `SyncQueue`, the `cloud_object_client` crate, the `get_cloud_objects_client` / `ObjectClient` graphql path, and the RTC server-push.
- **Make sync-state inert:** stop seeding the queue (`app/src/lib.rs:1709-1748`); `has_pending_content_changes()` stays false; `mark_object_as_synced` becomes a no-op; objects keep a local-only id (no `ServerCreationInfo` round-trip).

> **Correction applied (2026-06-08):** §2 originally listed `cloud_objects`, `cloud_object_models`, `cloud_object_persistence` in the *remove* bucket, and ADR-0006's Decision said "remove the `cloud_object_*` crates." The verified seam above shows those three are the **local store** and must be kept; only `cloud_object_client` + `SyncQueue` + the `ObjectClient` path are sync. §2's partition has been corrected (moved to a Keep line) and ADR-0006's Decision + Consequences updated to match. The original wording is preserved in ADR-0006's correction note for the history trail.

## 10. Platform & build  → ADR-0007
- **macOS / Metal — primary, most complete** (NSApplication, CoreText, dock/menu, codesign). Linux (wgpu/Nix) second; Windows (wgpu/DXC); wasm experimental.
- Build: `./script/bootstrap` → `./script/run`; binary `warp-oss`. macOS deps: Xcode CLT, `MACOSX_DEPLOYMENT_TARGET`, protobuf, cmake, clang.

## 11. Map → ADR / Spec crosswalk
| Finding | Feeds |
|---|---|
| Seam isolation + crate partition | ADR-0001, SPEC §4 |
| Three egress seams + allowlist at `execute_inner` | ADR-0002, SPEC §5.1 |
| `LocalAIClient` + `generate_multi_agent_output` redirect | ADR-0003, SPEC §5.2 |
| Auth gate + local-user stub | ADR-0004, SPEC §5.7 |
| `record_event` chokepoint + Sentry features | ADR-0005, SPEC §8 |
| SQLite keep/drop tables | ADR-0006, SPEC §5.8 / §6 |
| Platform matrix | ADR-0007, SPEC §10 |
| BYO-CLI harnesses + `pi` net-new | ADR-0008 / 0009, SPEC §5.3 |
| MCP capability gaps | ADR-0011, SPEC §5.4 |

> **Sync subsystem note (resolved 2026-06-08):** the cloud-sync map gap is closed — see §9 *Cloud-sync internals*. Verified result: local SQLite is the source of truth, `CloudModel` + the `cloud_object_models`/`cloud_object_persistence`/`cloud_objects` crates are the **local store** (keep), and only `SyncQueue` + `cloud_object_client` + the `ObjectClient` graphql path are the sync transport (remove). This corrects §2's remove-list and ADR-0006's Decision wording (flagged in §9).
