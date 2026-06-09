# Drive — Technical Specification

*Status: Wave 0–2 foundation drafted (the strip + native BYOK AI + secrets + persistence). Wave 3+ sections (§5.3–§5.5) remain scaffold; their decisions are now Accepted (ADR-0009/0010/0011, 2026-06-09) and await detailed spec work. Grounded in `architecture-map.md` and the Accepted ADRs.*

## 1. Overview

Drive is a fork-and-strip of `warpdotdev/warp` reduced to a local-first, zero-egress-by-default agentic terminal (`README.md`). We keep Warp's terminal⇄AI depth and its local SQLite store; we remove analytics, sign-in, cloud sync, crash reporting, autoupdate, and every other network surface, and rebuild the AI to call providers directly with the user's own key. The *only* outbound traffic Drive itself makes is to the LLM providers and MCP servers the user configures.

This spec covers the **Wave 0–2 foundation** (`ROADMAP.md`): get the OSS build running, install and enforce the egress guardrail, strip the cloud/auth/telemetry surfaces, and stand up the native BYOK AI client with a local secrets vault. CLI-agent hosting, MCP host capabilities, and the agent-asset loader (Wave 3) are out of scope here and left as scaffold.

## 2. Background — how Warp is built

*Distilled from `architecture-map.md` §1–§10; re-verify line numbers on edit.*

- **Workspace.** Rust cargo workspace, ~72 crates; main binary `app/` (bins `warp` and `warp-oss`). Custom GPU UI framework **WarpUI** (`crates/warpui` + `warpui_core`, MIT); all other crates AGPL-3.0. Rendering: Metal (macOS, primary) + wgpu (Linux/Windows/wasm). Toolchain Rust 1.92.0 (`rust-toolchain.toml`). (map §1)
- **Precedent build channel.** `Oss` (`app/src/bin/oss.rs`) already ships with `telemetry_config`, `crash_reporting_config`, and `autoupdate_config` = `None` — the strip starts from a channel that is already partly inert. (map §1)
- **Persistence.** Diesel + SQLite (`crates/persistence`), ~51 tables, fully local, degrades gracefully offline (`persistence::initialize` → `None` on failure, `app/src/lib.rs:1193`). (map §9)
- **Network seam.** `ServerApiProvider` owns the main client (`app/src/lib.rs:~1155`); telemetry and MCP hold their **own** independent clients. The true egress chokepoint is `http_client::Client::execute_inner` (`crates/http_client/src/lib.rs:356`), which already exposes a `before_request_sent` hook (field `:64`, invoked `:363`). (map §3, §5)
- **AI seam.** Injected as `Arc<dyn AIClient>` at `app/src/lib.rs:1126` (`let ai_client = server_api_provider.as_ref(ctx).get_ai_client()`), but the chat/agent stream bypasses the trait via `generate_multi_agent_output()` (`app/src/ai/agent/api/impl.rs:14` → `app/src/server/server_api.rs:1291`): protobuf request → SSE. Warp's *server* does the provider translation. (map §3, §6)
- **Auth seam.** `AuthState` / `AuthStateProvider` (`crates/warp_server_auth`), ~50 read sites; first-launch gate at `app/src/root_view.rs:1664-1699`; AI account-gate at `app/src/settings/ai.rs:1549-1554`. (map §3, §7)

## 3. Goals / Non-goals (technical)

**Goals (Wave 0–2):**
- The OSS build compiles and runs on macOS/Metal, rebranded to Drive. (ADR-0001, 0007)
- Default-deny egress, enforced at the client seams and verified by an audit test that stays green. (ADR-0002)
- Fully offline operation with AI temporarily disabled (Wave 1 gate), then native AI talking **directly** to the user's provider with their key (Wave 2 gate). (ADR-0003, 0004)
- Local secrets vault for API keys, de-coupled from GCP. (PRD §6.6)
- Local SQLite retained as the source of truth; cloud sync removed at the transport seam. (ADR-0006)

**Non-goals (Wave 0–2):**
- CLI-agent hosting, full MCP host capabilities, agent-asset manager (Wave 3 — decided in ADR-0009/0010/0011; spec + implementation pending).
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
1. The `AIClient` trait (`app/src/server/server_api/ai.rs:998`, ~60 methods, sole impl `ServerApi`) — mostly cloud features (task mgmt, billing, conversation sync). Injected at `app/src/lib.rs:1126`.
2. The actual chat/agent stream, which **bypasses the trait** via `generate_multi_agent_output()` (`app/src/ai/agent/api/impl.rs:14` → `app/src/server/server_api.rs:1291`): protobuf `warp_multi_agent_api::Request` → SSE `ResponseEvent`. The provider translation Warp does **server-side** is what a BYOK fork ports client-side (§5.2).

### 4.3 Bootstrap after surgery
*The `app/src/lib.rs` → `run_internal` → `initialize_app` sequence, with removed hooks marked (map §4).*

- **Pre-loop:** feature flags `:782`; ~~Sentry `:785-791`~~ (cfg `crash_reporting`, remove); logging `:800` (keep); TLS `:833`; PTY spawner `:940`; platform AppBuilder `:951`.
- **initialize_app:** (`app/src/lib.rs:1079`) settings `:1116` (keep); ~~`AuthState::initialize :1135`~~ → local-user stub (§5.7); ~~`ServerApiProvider::new :1158`~~ → trimmed/removed in 2.4; ~~`AuthManager :1168`~~; GPUState `:1176`; persistence `:1193` (**keep**); `ApiKeyManager::new :1336` (**keep**, §5.6); ~~`crash_reporting::init :1346`~~; ~~autoupdate `:1359`~~; ~~experiments `:1376`~~; ~~`remote_server :1416`~~; module inits `:1617-1665` (`ai`/`terminal`/`input`/`editor` keep; `auth`/`onboarding` remove); ~~`TelemetryCollector :1609-1612`~~; ~~`CloudModel + SyncQueue :1719-1748`~~ → **keep `CloudModel`, remove `SyncQueue`** (§5.8).
- **AI injection:** `let ai_client = server_api_provider.as_ref(ctx).get_ai_client()` at `app/src/lib.rs:1126` becomes the `LocalAIClient` injection point (§5.2). (`:1162` is stale — that line is `let model_event_sender = persistence_writer.sender()`; verified 2026-06-09.)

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

- **`LocalAIClient`** — implements the `AIClient` trait (`app/src/server/server_api/ai.rs:998`). Injected at `app/src/lib.rs:1126` in place of `ServerApi`. The trait has ~35 methods; the per-method contract for `LocalAIClient` is:

  **Functional local stubs (called by the UI at startup or during normal local-user sessions):**
  - `get_feature_model_choices` (`:1029`) — return a `ModelsByFeature` built from `ApiKeys`/`CustomEndpoint` config (`crates/ai/src/api_keys.rs:23,33`); called at startup via `app/src/ai/llms.rs:1085`.
  - `get_available_harnesses` (`:1031`) — return a static list of locally-safe harnesses (omit cloud-only ones); called via `app/src/ai/harness_availability.rs:349`.
  - `get_request_limit_info` (`:1017`) — return a sentinel `RequestUsageInfo` indicating unlimited / local; called via `app/src/ai_assistant/requests.rs:137` and `app/src/ai/request_usage_model.rs:234`.
  - `generate_commands_from_natural_language` (`:999`) — functional: call LLM directly; called via `app/src/search/command_search/warp_ai.rs:197`.
  - `generate_dialogue_answer` (`:1005`) — functional: call LLM directly; called via `app/src/ai_assistant/requests.rs:187`.
  - `generate_metadata_for_command` (`:1012`) — functional: call LLM directly; called via `app/src/workflows/workflow_view.rs:2605` and `app/src/drive/workflows/ai_assist.rs:97`.

  **Graceful `Err` stubs (cloud-only, not triggered in local-user sessions):** all remaining methods — `get_conversation_usage_history`, `list_connected_self_hosted_workers`, `get_free_available_models`, `update_merkle_tree`, `generate_code_embeddings`, `provide_negative_feedback_response_for_ai_conversation`, `create_agent_task` / `update_agent_task`, `spawn_agent`, `upload_local_handoff_snapshot`, `fork_conversation`, `list_ambient_agent_tasks` / `get_ambient_agent_task` / `list_agent_runs_raw` / `get_agent_run_raw`, `submit_run_followup`, `get_scheduled_agent_history`, `get_ai_conversation` / `list_ai_conversation_metadata` / `get_ai_conversation_format` / `get_block_snapshot` / `delete_ai_conversation`, `list_skills`, `list_agents*` / `get_agent*` / `create_agent*` / `update_agent*` / `delete_agent`, `cancel_ambient_agent_task`, `get_task_git_credentials`, `get_task_attachments`, file-artifact methods, `send_agent_message` / `list_agent_messages` / `update_event_sequence_on_server`, `report_agent_event`. Return `Err(anyhow::anyhow!("not supported in local mode"))`. Do NOT use `unimplemented!()` — it panics; a typed `Err` is caller-safe. (`fork_conversation` and `spawn_agent` are reachable from `app/src/workspace/view.rs:12907,14553` but only via cloud/ambient-agent paths that require a server run ID, which is absent in local mode.)

- **`LocalMultiAgentBackend`** — replaces the server round-trip in `generate_multi_agent_output()` (`app/src/ai/agent/api/impl.rs:14`): translates `warp_multi_agent_api::Request` into provider-native calls (OpenAI / Anthropic / Google / generic OpenAI-compatible or local Ollama), streams provider responses back as `ResponseEvent`s. Tool-call schemas already map closely to Anthropic's tool-use format (ADR-0003).

  **Crate / module home.** All new Wave-2 AI code lives inside the existing **`crates/ai/`** workspace crate. No new workspace crate is created. `LocalAIClient` → `crates/ai/src/local_client.rs`; `LocalMultiAgentBackend` and the `LocalProviderBackend` trait → `crates/ai/src/local_backend/mod.rs`; provider adapters → sub-modules of `crates/ai/src/local_backend/`. The `app/` crate already depends on `crates/ai`; only new `mod` declarations in `crates/ai/src/lib.rs` are required.

  **`ResponseEvent` stream contract** (`app/src/ai/agent/api.rs:135,138`; generated proto type: `warp.multi_agent.v1.rs:5541`). The type is a protobuf oneof with exactly three top-level variants:
  - `ResponseEvent::Type::Init(StreamInit)` — sent exactly once as the first event; carries `conversation_id`, `request_id`, `run_id`. **Required in 2.1:** emit with locally-generated UUIDs; `run_id` = local task ID.
  - `ResponseEvent::Type::ClientActions(ClientActions)` — carries `Vec<ClientAction>`; each `ClientAction` is a oneof over 13 action variants (tags 1,3–14): `CreateTask`, `AddMessagesToTask`, `UpdateTaskMessage`, `AppendToMessageContent`, `ShowSuggestions`, `UpdateTaskSummary`, `UpdateTaskDescription`, `BeginTransaction`, `CommitTransaction`, `RollbackTransaction`, `StartNewConversation`, `UpdateTaskServerData`, `MoveMessagesToNewTask`. **Required for 2.1:** `CreateTask`, `AddMessagesToTask`, `AppendToMessageContent`, `BeginTransaction`, `CommitTransaction` — the minimal set driving the agent task/message UI. **Deferred to 2.3:** `UpdateTaskSummary`, `UpdateTaskDescription`, `ShowSuggestions`, `UpdateTaskServerData`, `MoveMessagesToNewTask`, `StartNewConversation`, `RollbackTransaction`; stub as `ClientActions` with an empty `actions` vec for these paths.
  - `ResponseEvent::Type::Finished(StreamFinished)` — sent exactly once as the final event; carries completion reason + token usage. **Required for 2.1:** emit with a `Reason` variant (use the natural-stop reason); cloud-billing fields (`request_cost`, `conversation_usage_metadata`, `should_refresh_model_config`) default to zero/false.

  `StreamFinished::reason` sub-variants (exhaustive; verified from `app/src/ai/blocklist/controller.rs:2927-3054`):

  | `Reason` variant | Drive rendering |
  |---|---|
  | `Done(_)` / `None` | Normal success |
  | `Other(_)` | Generic error |
  | `ContextWindowExceeded(_)` | `RenderableAIError::ContextWindowExceeded` |
  | `QuotaLimit(_)` | `RenderableAIError::QuotaLimit` |
  | `LlmUnavailable(_)` | `RenderableAIError::LlmUnavailable` |
  | `InvalidApiKey(InvalidApiKeyDetails)` | `RenderableAIError::InvalidApiKey` |
  | `InternalError(InternalError { message })` | `RenderableAIError::InternalError` |
  | `MaxTokenLimit(_)` | `RenderableAIError::ContextWindowExceeded` (same rendering path) |

  `LocalMultiAgentBackend` maps provider-native error responses to these `Reason` variants. It must not produce any `Reason` outside this set — the controller's match is exhaustive.

  **Injection strategy for `generate_multi_agent_output`** (`app/src/ai/agent/api/impl.rs:14`). The current function takes `Arc<ServerApi>` directly — not `Arc<dyn AIClient>`. The plan: add a **new sibling function** `generate_multi_agent_output_local` in `app/src/ai/agent/api/local_impl.rs` that takes `Arc<dyn LocalProviderBackend>` (a minimal new trait with one method: `stream_request(&self, params: RequestParams) -> ResponseStream`). The existing `generate_multi_agent_output` is **not modified**; the call site gains a branch — if `LocalAIClient` is active, dispatch to the local variant. This leaves the cloud SSE path unchanged.

  **HTTP client injection.** `LocalMultiAgentBackend::new` accepts `Arc<http_client::Client>` directly, mirroring `ServerApi::new_with_parts` (`app/src/server/server_api.rs:429-436`). The client is constructed via `http_client::Client::new()` at the injection point (`app/src/lib.rs:1126`, same call as `server_api.rs:410`) with the zero-egress allowlist hook installed before handoff (§5.1). It is threaded into `LocalMultiAgentBackend::new(client)` and shared across all provider adapters. No adapter constructs its own `reqwest::Client` — all calls pass through the egress chokepoint.

  **Wave 2.2 provider adapter conformance criteria.** An adapter passes its gate when:
  1. **Mock-endpoint unit test** — exercises the adapter against a captured SSE fixture (`crates/ai/src/local_backend/tests/<provider>/`) using `http_client::Client::new_for_test()` (precedent at `app/src/server/server_api.rs:470`); asserts the emitted `ResponseEvent` sequence matches `Init → ClientActions* → Finished(Done)`.
  2. **Egress audit stays green** — with the adapter wired in and no provider key configured, the zero-egress audit test (§9) must stay green (no outbound connections).
  3. **Integration smoke test (env-var gated)** — gated on `DRIVE_TEST_<PROVIDER>_API_KEY`; sends a minimal single-turn request and asserts a non-error `Finished`. Excluded from CI; runs in developer environments only.

- **Provider config reuse:** `ApiKeys` / `CustomEndpoint` (`crates/ai/src/api_keys.rs:23,33`) already model OpenAI/Anthropic/Google **and** a custom endpoint (url + key + models) — the `CustomEndpoint` path gives local/Ollama "for free."
- **Context assembled** (map §6): blocks (`app/src/ai/block_context.rs`), cwd, attachments, MCP tools, project rules (AGENTS.md), git status. **`SearchCodebase` is dropped in P1** (codebase semantic search is server-side today, `GetRelevantFragmentsQuery`) and re-added later atop a local embedding runtime.
- **Provider adapters (Wave 2.2)** parallelize among themselves once `LocalMultiAgentBackend` and the `LocalProviderBackend` trait are published (Wave 2.1 gate).

#### Wave 2.3 — Stream tool-loop

*This subsection specifies the six design questions left open after 2.1/2.2. Every claim is grounded in the source files cited.*

**Tool-call loop ownership — `generate_multi_agent_output_local` runs the loop internally.**

`generate_multi_agent_output_local` (`app/src/ai/agent/api/local_impl.rs`, to be created) owns the agentic loop. It does NOT emit a `ClientActions` event carrying a pending tool call and wait for the controller to re-invoke it. The existing controller (`app/src/ai/blocklist/controller/response_stream.rs:85-98`) treats each call to `generate_multi_agent_output` as a single async future and does not know how to re-enter that future for a follow-up turn — it only calls `inject_pending_events_for_request` (`controller.rs:1776`) after the *stream closes* to drain queued orchestration events. Making the controller drive the loop would require a new controller-level protocol and significant changes to `BlocklistAIController`; running the loop inside `generate_multi_agent_output_local` requires no controller changes and keeps the loop logic colocated with the provider adapter code.

The internal loop sequence is:

```
1.  Build provider request from RequestParams (translate RequestParams → provider-native body).
2.  POST to provider endpoint; stream the response.
3.  As content chunks arrive, emit AppendToMessageContent ClientActions events downstream.
4.  When the provider signals a tool call:
    a. Emit the tool-call message via AddMessagesToTask.
    b. Dispatch the tool (§ MCP dispatch / § shell dispatch below).
    c. Await the tool result.
    d. Append a tool-result message to the conversation history.
    e. Loop back to step 1 with the updated history.
5.  When the provider signals a natural stop (or the loop-termination policy fires),
    emit Finished(Done) and return.
```

The `ResponseStream` entity in the controller (`response_stream.rs:42`) holds a single `SpawnedFutureHandle` wrapping the entire loop future. The stream of `ResponseEvent`s flows through the existing `async_channel` already used for the cloud SSE path — no structural changes to `ResponseStream` are required.

**MCP tool dispatch wire protocol.**

`CallMcpTool` is already in `get_supported_tools` (`app/src/ai/agent/api/impl.rs:176`). In the local loop, when the provider emits a tool call of type `CallMcpTool`, `generate_multi_agent_output_local` dispatches it by calling `TemplatableMCPServerManager` **through the existing `CallMCPToolExecutor` path** — specifically `reconnecting_peer.call_tool(rmcp::model::CallToolRequestParams::new(name).with_arguments(args))` (`app/src/ai/blocklist/action_model/execute/call_mcp_tool.rs:145-151`). The local backend reaches the manager via an injected `Arc<TemplatableMCPServerManager>` (a `SingletonEntity` already accessible via `as_ref(ctx)` in executor context; at the `generate_multi_agent_output_local` boundary it must be passed as a parameter because the function runs outside the WarpUI entity graph).

The result is a `Result<rmcp::model::CallToolResult, rmcp::ServiceError>`. The local backend converts it to a `message::Message::ToolResult` using the same logic as `handle_call_tool_result` (`call_mcp_tool.rs:208-279`): if `result.is_error == Some(true)` the tool result content carries the error text; `ServiceError` maps to an error-content tool result. This result is appended to the conversation history as a `ToolResult` message with the matching `tool_call_id` before the next provider turn.

Timeout policy: MCP tool calls are bounded by `rmcp::ServiceError::Timeout`; the local backend does not add a separate timeout layer on top of the rmcp transport timeout. A `ServiceError::Timeout` produces an error-content tool result, not a loop abort — the provider decides whether to retry or stop.

**Shell command execution integration.**

`RunShellCommand` is in `get_supported_tools` (`impl.rs:179`). The local backend does NOT invoke shell commands directly or duplicate the PTY pipeline. Instead it emits the tool call as an `AddMessagesToTask` `ClientActions` event carrying a `message::Message::ToolCall` of type `RunShellCommand`, then waits for a tool result to arrive back via the loop's pending-events channel. The actual execution is handled by the existing `ShellCommandExecutor` (`app/src/ai/blocklist/action_model/execute/shell_command.rs:38`) which owns the PTY, the block wait logic, and the `MAX_AGENT_DELAY_DURATION = 120 s` cap (`shell_command.rs:56`). When `ShellCommandExecutor` finishes it publishes an `AIAgentActionResultType::RunShellCommand(…)` into `OrchestrationEventService`; the controller drains it via `inject_pending_events_for_request` (`controller.rs:1776`) and calls `generate_multi_agent_output_local` again with the tool result in the `RequestParams.tasks` history.

Permissions: `RunShellCommand` auto-execution is governed by `BlocklistAIPermissions::can_execute_command` (which reads `autonomy_level` / `AgentModeCodingPermissionsType` from settings — `permissions.rs:133`). The local backend is transparent to this: it emits the tool call and lets the existing permission gate decide whether to auto-execute or prompt the user. The `autonomy_level` field is already serialized into `RequestParams` (`impl.rs:91`) and forwarded to `LocalMultiAgentBackend` as part of the existing `RequestParams` struct — no new field or parameter is needed.

**Deferred `ClientActions` variants — emission contract.**

The seven deferred variants all have defined emission triggers in the local backend:

| Variant | Emission trigger in local backend |
|---|---|
| `UpdateTaskSummary` | After the loop's final provider turn completes (natural stop). Emit once with the first 120 chars of the assistant's last message as the summary string. The Warp server uses a secondary LLM call for summarization; the local backend uses a deterministic truncation to avoid an extra round-trip. |
| `UpdateTaskDescription` | Emit at the same time as `UpdateTaskSummary`, populated with the user's original query string from `RequestParams`. |
| `ShowSuggestions` | Not emitted by the local backend. The server generates follow-up suggestions using a secondary LLM call; omitting this is acceptable in Wave 2.3 — the suggestion-chip UI is additive. Stub as an empty `ClientActions` (zero `actions`) for any code path that expects it. |
| `UpdateTaskServerData` | Not emitted. This carries cloud-side task metadata (ambient-agent run IDs, etc.) that has no local equivalent. Stub as empty `ClientActions`. |
| `MoveMessagesToNewTask` | Emitted when the provider signals context exhaustion mid-loop (i.e., a `ContextWindowExceeded` stop reason on an intermediate turn rather than the final turn). Move all messages from the current task into a new synthetic task ID and continue. |
| `StartNewConversation` | Not emitted by the local backend in Wave 2.3; the local backend has no equivalent of the server's ambient-agent "spawn new conversation" logic. Stub as empty `ClientActions`. |
| `RollbackTransaction` | Emitted when the loop exits via a fatal-error path (provider returns an unrecoverable error on a turn that already emitted `BeginTransaction`). Always pair a `RollbackTransaction` with any open `BeginTransaction` before emitting `Finished`. |

**Loop termination policy.**

The loop stops when any of the following conditions is true, in priority order:

1. **Provider natural stop** — the provider's stop reason is not `tool_use` / `tool_calls` (OpenAI) or `end_turn` with pending tools (Anthropic). Emit `Finished(Done)`.
2. **Max-turn limit** — the loop has executed ≥ `MAX_TOOL_LOOP_TURNS = 32` tool-dispatch round-trips without a natural stop. Emit `Finished(InternalError { message: "tool loop exceeded max turns (32)" })`. The limit is a `const` in `crates/ai/src/local_backend/mod.rs`; it is not exposed as user config in Wave 2.3.
3. **Context exhaustion on intermediate turn** — provider returns `ContextWindowExceeded` on a turn that is not the first turn. Emit `MoveMessagesToNewTask` (see table above), then continue in a new task context; if the new task also exhausts context immediately, emit `Finished(ContextWindowExceeded)`.
4. **Fatal provider error** — provider returns a non-retryable HTTP error (4xx that is not 429, or 5xx after one retry). Map to the appropriate `StreamFinished::reason` variant (§5.2 `StreamFinished::reason` table) and emit `Finished`. If a `BeginTransaction` has been emitted, emit `RollbackTransaction` first.
5. **Cancellation** — the `cancellation_rx` oneshot fires. The loop drops the in-flight provider future and emits nothing further (the controller's `ResponseStream::cancel` path already handles the `Finished` emission via `ResponseStreamEvent::AfterStreamFinished` — `response_stream.rs:176-177`).
6. **Tool error, non-fatal** — a `CallMcpTool` or `RunShellCommand` result carries an error but the provider is still running. Append the error-content tool result and continue the loop. The provider decides whether to retry or stop.

**Wave 2.3 test specification.**

The conformance gate for 2.3 is:

1. **Multi-turn fixture test** (`crates/ai/src/local_backend/tests/tool_loop/`). A canned fixture drives `generate_multi_agent_output_local` against a mock `LocalProviderBackend` that returns a scripted sequence: `Turn 1 → tool call (CallMcpTool)`, `Turn 2 → tool call (RunShellCommand)`, `Turn 3 → natural stop`. The mock `TemplatableMCPServerManager` stub returns a fixed `CallToolResult::Success`. The mock shell channel immediately delivers a `RunShellCommand` result. Assertions:
   - `ResponseEvent` sequence: `Init`, `BeginTransaction`, `AddMessagesToTask` × 2 (tool calls), `AppendToMessageContent` × N (content chunks), `CommitTransaction`, `Finished(Done)`.
   - Both tool calls receive a `tool_result` message in the history passed to Turn 2 and Turn 3 respectively.
   - `UpdateTaskSummary` and `UpdateTaskDescription` are emitted after `CommitTransaction`.

2. **Max-turn termination test.** A mock backend that always returns a `tool_use` stop reason. Assert that the loop emits `Finished(InternalError { … "max turns" … })` after exactly 32 tool dispatches.

3. **Cancellation test.** Drop the `cancellation_rx` sender after Turn 1. Assert the loop future resolves without emitting `Finished` (the controller's cancel path handles it).

4. **MCP fatal-error test.** Mock `call_tool` returning `ServiceError::McpError`. Assert the loop appends an error-content tool result and continues (does not abort).

5. **Egress audit stays green** — with the tool-loop wired in and no keys configured, the egress audit test (§9) stays green.

### 5.3 CLI-agent host
*[Scaffold — Wave 3. ADR-0009 **Accepted**: harness chassis + per-agent escalation to the richest verified structured surface; parity bar = native rendering, resume, config/asset propagation, budget hooks.]* The `ThirdPartyHarness` already works client-side (`app/src/ai/agent_sdk/driver/harness/`); `pi`/`omp` is net-new. Per-agent surface verification (Claude Agent SDK / stream-json, Codex exec --json / app-server, pi RPC) is this section's spec work under 0009.

### 5.4 MCP subsystem
*[Scaffold — Wave 3. ADR-0011 **Accepted**: full current-protocol client coverage in two tiers — Tier 1 prompts/roots/subscriptions (rmcp wiring), Tier 2 elicitation then consent-gated sampling (off by default, per-server consent + ADR-0014 budget).]* Today only `tools` + `resources` are wired (`crates/mcp/src/runtime.rs:320-321`, verified 2026-06-09); the rmcp SDK already carries the rest of the protocol surface (`crates/mcp/Cargo.toml:20,35`).

### 5.5 Agent-asset loader + skill manager
*[Scaffold — Wave 3. ADR-0010 **Accepted**: discover in place (never copy/own the CLI agents' files), load natively into context assembly + palette, manage in one in-app UI; Drive-created assets write to `~/.agents` so other agents inherit them.]* Warp's existing skill subsystem (`app/src/ai/skills/`, `SkillManager` at `skill_manager.rs:54`) and rules loading (`metadata_project_rules.rs`; `~/.agents/AGENTS.md`) are the foundation; per-format adapters for `~/.claude` / `~/.codex` layouts are this section's spec work under 0010.

### 5.6 Secrets vault
*PRD §6.6. ADR-0015 (Accepted; non-macOS audit deferred). Remove `managed_secrets` / `managed_secrets_wasm` and their GCP egress; the OS-keychain backend is already in place.*

**What is already done:** `ApiKeyManager` (`crates/ai/src/api_keys.rs:5-9, 349-394`) already uses `warpui_extras::secure_storage` (OS keychain on macOS) as its persistence backend — keys are serialized to JSON and stored under `"AiApiKeys"` with deferred async writes that avoid blocking event processing. No backend swap is needed or was ever needed. The `ApiKeyManager` init at `app/src/lib.rs:1336` is kept as-is.

**What Wave 2.5 must actually do — removal work only:**

1. **Delete `managed_secrets` and `managed_secrets_wasm` crates** from the workspace (`Cargo.toml` root + `app/Cargo.toml`). These reach `iamcredentials.googleapis.com` via GCP federated workload identity (`crates/managed_secrets/src/gcp.rs`); the egress is cut by removing the crate entirely.

2. **Remove `ManagedSecretManager` init** at `app/src/lib.rs:1352-1353` (`ManagedSecretManager::new(server_api_provider.as_ref(ctx).get_managed_secrets_client(), …)`). The `ActorProvider` trait (`crates/managed_secrets/src/manager.rs:26-28`) exists solely to surface a GCP workload-identity actor UID — it has no meaning without GCP federation and does not need to be stubbed, only deleted along with the crate.

3. **Remove or stub call sites** (full inventory — touch every one to avoid compile errors or dead code):

   | File | Lines (approx.) | Nature of reference |
   |---|---|---|
   | `app/src/lib.rs` | `:221, :1352-1353` | `use warp_managed_secrets::ManagedSecretManager`; constructor call |
   | `app/src/features.rs` | `:336` | `#[cfg(feature = "warp_managed_secrets")]` guard — remove feature gate |
   | `app/src/server/server_api.rs` | `:7, :41, :1563` | `pub mod managed_secrets`; `use … ManagedSecretsClient`; `get_managed_secrets_client()` accessor |
   | `app/src/server/server_api/managed_secrets.rs` | entire file | GQL-backed `ManagedSecretsClient` impl — delete |
   | `app/src/ai/auth_secret_types.rs` | entire file | maps `ManagedSecretType` → `ManagedSecretValue` for GCP-issued secrets — delete |
   | `app/src/ai/harness_availability.rs` | `:9-10, :210, :220, :270, :274, :311` | `ManagedSecretManager` handle reads; secret-value dispatch — remove or replace with `ApiKeyManager`-sourced values |
   | `app/src/ai/aws_credentials.rs` | `:12-13, :337` | `IdentityTokenOptions`; `ManagedSecretManager::handle` for STS token — remove GCP-STS path; Drive does not support managed Bedrock credentials |
   | `app/src/ai/agent_sdk/secret.rs` | `:17, :19-20, :222, :289, :373, :494` | `ManagedSecret{Type}`, `SecretOwner`, `ManagedSecretManager::handle` — cloud secret CRUD UI; remove or stub |
   | `app/src/ai/agent_sdk/federate.rs` | `:10, :47, :49, :98` | `ManagedSecretManager::handle` → `issue_task_identity_token` — GCP federation flow; delete |
   | `app/src/ai/agent_sdk/mod.rs` | `:38, :1123` | `use warp_managed_secrets::ManagedSecretManager`; `task_secrets` resolution call — remove |
   | `app/src/ai/agent_sdk/driver.rs` | `:31, :233, :277, :903, :3214-3314` | `ManagedSecretValue` typed-env-var injection into harness — replace with `ApiKeys` fields from `ApiKeyManager` (available via the §5.2 BYOK path) |
   | `app/src/ai/agent_sdk/driver_tests.rs` | `:18, :461-902` | `ManagedSecretValue` test fixtures — update tests to use `ApiKeys` |
   | `app/src/ai/agent_sdk/driver/harness/gemini.rs` | `:13` | `ManagedSecretValue` import — update to `ApiKeys` field |
   | `app/src/ai/agent_sdk/driver/harness/mod.rs` | `:18` | same |
   | `app/src/ai/agent_sdk/driver/harness/claude_code.rs` | `:15` | same |
   | `app/src/ai/agent_sdk/driver/harness/codex.rs` | `:15` | same |
   | `app/src/ai/agent_sdk/driver/cloud_provider/aws.rs` | `:11, :96-99` | `ManagedSecretManager::handle` → `issue_task_identity_token` for AWS — delete GCP-STS path |
   | `app/src/ai/agent_sdk/driver/cloud_provider/gcp.rs` | `:8` | `GcpCredentials` / `GcpFederationConfig` — delete or stub |
   | `app/src/terminal/view/ambient_agent/auth_secret_ftux_view.rs` | `:6` | `SecretOwner` UI — remove or replace with local key-entry UI |
   | `app/src/terminal/view/ambient_agent/auth_secret_selector.rs` | `:10` | same |
   | `app/src/terminal/view/ambient_agent/delete_auth_secret_confirmation_dialog.rs` | `:4` | same |

4. **Verify the egress audit test stays green** after removal: `iamcredentials.googleapis.com` must appear in the explicit-negative assertions in the audit test (§9).

**Test specification for this track:**

- **Round-trip test:** write a key via `ApiKeyManager::update_keys`, simulate a process restart (re-construct `ApiKeyManager` via `load_keys_from_secure_storage`), assert the key is present and equal. Run against the OS keychain (integration) and a mock `secure_storage` (unit). Source anchor: `crates/ai/src/api_keys.rs:349-394`.
- **No-managed-secrets-egress test:** in the egress audit harness (§9), assert that no request reaches `iamcredentials.googleapis.com` during `initialize_app` and during a full agent task invocation with `ApiKeyManager`-sourced keys. This is additive to the existing audit test — add an explicit negative assertion for the GCP IAM host alongside the Firebase / RudderStack / Sentry assertions.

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

- **Egress audit test (standing gate, ADR-0002, ROADMAP):** intercept `http_client::Client::execute_inner` (`crates/http_client/src/lib.rs:356`), run `initialize_app` with no credentials, assert contacted hosts ⊆ {user LLM endpoint, user MCP URLs}; explicit negative assertions for Firebase / RudderStack / Sentry / `iamcredentials.googleapis.com`. Must be green from Wave 1 onward. Starts red in Wave 0.2 (default-deny installed before the strip lands).
- **Build/run gate:** Drive builds & runs on macOS/Metal (Wave 0); runs fully offline with AI disabled (Wave 1 P0 gate); native agent talks directly to the user's provider (Wave 2 P1 gate).
- **Render/PTY parity checks:** terminal rendering and PTY behavior unchanged after the strip (kept crates are untouched at the core).
- **Wave 1 offline smoke test:** after the strip lands (all 1.x tracks green), run Drive with no network and assert: terminal launches, PTY spawns a shell, no panic or error dialog appears on the AI settings screen. This is a manual or scripted check; it does not require UI automation.
- **Wave 2.2 provider adapter conformance:** per the criteria in §5.2 — mock SSE fixture test (`http_client::Client::new_for_test()`), egress audit stays green, env-var-gated integration smoke test.
- **Wave 2.3 tool-loop conformance:** per the criteria in §5.2 Wave 2.3 — multi-turn fixture test (Init→tool calls→Finished(Done)), max-turn termination test (32 turns → InternalError), cancellation test, MCP fatal-error test, egress audit stays green.

## 10. Build & rollout

*ADR-0007.*

- **Platform:** macOS / Metal first (NSApplication, CoreText, dock/menu, codesign); Linux (wgpu/Nix) fast-follow; Windows (wgpu/DXC) and wasm later (map §10).
- **Baseline channel:** start from the `Oss` build channel (`app/src/bin/oss.rs`), which already sets telemetry/crash/autoupdate config to `None` — binary `warp-oss`. Build path `./script/bootstrap` → `./script/run`. macOS deps: Xcode CLT, `MACOSX_DEPLOYMENT_TARGET`, protobuf, cmake, clang.
- **Zero-egress builds:** disable `cocoa_sentry` (kills the `build.rs` sentry-cocoa download) and vendor cargo deps (§5.1).
- **Sequencing:** the critical path is `0.1 build/rebrand → 1.2 auth→local-user → 2.1 LocalAIClient → 2.3 stream/tool-loop → 2.4 network gut` (ROADMAP). The `graphql`/`ServerApiProvider` core can't be fully removed until 2.4 (the AI path still references it through Wave 1).

> **Open question (flagged):** the upstream-rebase strategy (how to take future Warp changes onto the stripped fork) is named in the scaffold but not decided — candidate for an ADR once the strip is stable.

## 11. Open questions

*Consolidated from the sections above; each needs a decision before its track lands.*

1. **Upstream-rebase strategy (§10):** how to absorb future Warp changes onto the stripped fork.
2. **`AuthState` shim deletion (§5.7):** deferred by ADR-0004; revisit post-refactor.
3. **ADR-0015 Linux `secure_storage` fallback (§5.6):** `warpui_extras::secure_storage` behavior on Linux without a Secret Service daemon (headless CI, minimal environments) needs an audit before any Linux target ships. **Deferred (2026-06-09):** Linux support is out of current scope; the audit is a precondition of the wave that picks up Linux, not of Wave 2.5 (ADR-0015 now Accepted).

*Resolved (2026-06-09): `LocalMultiAgentBackend` event contract (§5.2) — `ResponseEvent::Type` has exactly three variants (`Init`, `ClientActions`, `Finished`); `StreamFinished::reason` has 8 sub-variants exhaustively enumerated from `app/src/ai/blocklist/controller.rs:2927-3054`. Crate home pinned to `crates/ai/`. `LocalProviderBackend` trait boundary defined. HTTP client injection pattern specified. Wave 2.2 conformance criteria specified (mock fixture + egress audit + env-var integration smoke). §5.2 and §9 updated.*

*Resolved (2026-06-09): per-phase acceptance criteria — Wave 1 offline smoke test, Wave 2.2 provider adapter conformance criteria, and Wave 2.3 tool-loop conformance criteria added to §9.*

*Resolved (2026-06-09): secrets vault backend — `ApiKeyManager` already uses `warpui_extras::secure_storage` (OS keychain); no backend swap needed. ADR-0015 Accepted (Linux-fallback audit deferred to the Linux wave). §5.6 rewritten to describe the actual removal work.*

*Resolved (2026-06-09): Wave 2.3 stream tool-loop design — loop ownership (internal to `generate_multi_agent_output_local`), MCP dispatch wire protocol (via existing `CallMCPToolExecutor` path + injected `Arc<TemplatableMCPServerManager>`), shell command integration (emit tool call, delegate execution to `ShellCommandExecutor`, await result via `OrchestrationEventService`), deferred `ClientActions` emission triggers (all seven variants specified), loop termination policy (6 conditions, `MAX_TOOL_LOOP_TURNS = 32`), and 2.3 test specification (5 tests) added to §5.2 and §9.*

*Resolved (2026-06-08): the crate-partition correction (cloud-object crates are local store, not sync) was applied across §4.1, §5.8, map §2/§9, and ADR-0006 — no longer open.*
