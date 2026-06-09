# ADR-0003: AI transport — replace Warp-proxied `AIClient` with a direct-to-provider BYOK client

- **Status:** Accepted
- **Date:** 2026-06-08
- **Deciders:** project author

## Context

We keep Warp's native terminal⇄AI integration but must sever its dependency on Warp's backend and account. Today every LLM call is proxied through Warp's servers and authenticated with a Firebase bearer token; Warp's *server* also translates Warp's internal request format into provider-native API calls. "Keep the LLM, drop auth + network" is therefore a re-architecture of the AI transport, not a deletion.

## Technical context

From `architecture-map.md` §6 (AI map):

- The `AIClient` trait (`app/src/server/server_api/ai.rs:998`) has ~60 methods, but most are **cloud features** (task management, billing, conversation sync). The sole impl is `ServerApi`.
- The **actual chat/agent stream bypasses the trait**: `generate_multi_agent_output()` (`app/src/ai/agent/api/impl.rs:14` → `app/src/server/server_api.rs:1291`) POSTs a protobuf `warp_multi_agent_api::Request` and reads an SSE stream of protobuf `ResponseEvent`s. The provider translation happens **server-side today**.
- `ApiKeys` / `CustomEndpoint` (`crates/ai/src/api_keys.rs:23,36`) already model OpenAI/Anthropic/Google **and** a custom endpoint (url + key + models).
- Single injection point: `let ai_client = server_api_provider.as_ref(ctx).get_ai_client()` at `app/src/lib.rs:1126`. (`:1162` was stale — that line is `let model_event_sender = persistence_writer.sender()`; corrected 2026-06-09.)
- **Codebase semantic search is server-side** (`GetRelevantFragmentsQuery`) — the deepest coupling.

## Decision drivers

- Preserve native, terminal-aware AI; BYO key; no Warp backend or account.
- Support OpenAI, Anthropic, Google, **and** a generic OpenAI-compatible / local (Ollama) endpoint.
- Minimize the rebuild surface; reuse existing model/key structures.

## Considered options

1. **`LocalAIClient` + `LocalMultiAgentBackend`** — pull the protobuf→provider translation client-side; inject locally.
2. **Local proxy shim** — a tiny localhost server replicating Warp's `/ai/multi-agent` contract. (Adds a process; conflicts with the zero-egress simplicity.)
3. **BYO-CLI only** — drop the native agent. Rejected: loses the differentiating depth (see ADR-0008).

## Decision

We will implement a **`LocalAIClient`** and a **`LocalMultiAgentBackend`**, injected at `app/src/lib.rs:1126`. The protobuf→provider translation Warp does server-side is ported client-side. **`SearchCodebase` is dropped in P1** and re-added later atop a local embedding runtime.

**`LocalAIClient` method contract** (verified against `app/src/server/server_api/ai.rs:998`):

*Functional local stubs (called by the UI at startup / during normal local sessions):*
- `get_feature_model_choices` — build `ModelsByFeature` from `ApiKeys`/`CustomEndpoint` config.
- `get_available_harnesses` — return a static list of locally-safe harnesses.
- `get_request_limit_info` — return a sentinel indicating unlimited/local.
- `generate_commands_from_natural_language`, `generate_dialogue_answer`, `generate_metadata_for_command` — call the configured LLM directly.

*Graceful `Err` stubs (cloud-only, not reachable in normal local-user sessions):* all remaining methods (task management, ambient-agent orchestration, conversation sync, code embeddings, cloud file artifacts, agent CRUD, etc.). Return `Err(anyhow::anyhow!("not supported in local mode"))`. `unimplemented!()` is forbidden — it panics.

**Crate home.** All new Wave-2 AI code lives in `crates/ai/` — no new workspace crate. `LocalAIClient` → `crates/ai/src/local_client.rs`; `LocalMultiAgentBackend` + `LocalProviderBackend` trait → `crates/ai/src/local_backend/mod.rs`; provider adapters → `crates/ai/src/local_backend/<provider>.rs`. Only new `mod` declarations in `crates/ai/src/lib.rs` are required.

**`LocalMultiAgentBackend` `ResponseEvent` contract** (generated type: `warp.multi_agent.v1.rs:5541`; stream type alias: `app/src/ai/agent/api.rs:135,138`). The stream must emit exactly three event kinds in order:
1. `Init(StreamInit)` — first event; `conversation_id`/`request_id`/`run_id` are locally-generated UUIDs.
2. `ClientActions(ClientActions)` — zero or more; carries `Vec<ClientAction>`. Required variants for 2.1: `CreateTask`, `AddMessagesToTask`, `AppendToMessageContent`, `BeginTransaction`, `CommitTransaction`. Remaining 8 variants deferred to 2.3 (stub as empty `actions` vec).
3. `Finished(StreamFinished)` — final event; use natural-stop `Reason`; cloud-billing fields default to zero/false.

`StreamFinished::reason` sub-variants (exhaustive; verified `app/src/ai/blocklist/controller.rs:2927-3054`): `Done(_)` (normal success), `Other(_)` (generic error), `ContextWindowExceeded(_)`, `QuotaLimit(_)`, `LlmUnavailable(_)`, `InvalidApiKey(InvalidApiKeyDetails)`, `InternalError(InternalError { message })`, `MaxTokenLimit(_)` (renders same as `ContextWindowExceeded`). No other variants exist; the controller match is exhaustive.

**`generate_multi_agent_output` injection** (`app/src/ai/agent/api/impl.rs:14` takes `Arc<ServerApi>` — not a trait object). Chosen approach: add a new sibling function `generate_multi_agent_output_local` in `app/src/ai/agent/api/local_impl.rs` taking `Arc<dyn LocalProviderBackend>` (a minimal new trait: `stream_request(&self, params: RequestParams) -> ResponseStream`). The existing cloud function is not modified; the call site gains a branch that dispatches locally when `LocalAIClient` is active.

**HTTP client injection.** `LocalMultiAgentBackend::new(client: Arc<http_client::Client>)` — client constructed at `app/src/lib.rs:1126` via `http_client::Client::new()` (same call site pattern as `server_api.rs:410`) with the zero-egress allowlist hook installed before handoff (ADR-0002). Shared across all provider adapters; no adapter creates its own `reqwest::Client`.

**Wave 2.2 provider adapter conformance** (parallel gate). Each adapter must: (1) pass a mock SSE fixture test using `http_client::Client::new_for_test()` (`server_api.rs:470` precedent), asserting `Init → ClientActions* → Finished(Done)`; (2) keep the egress audit test green with no provider key configured; (3) pass an env-var-gated (`DRIVE_TEST_<PROVIDER>_API_KEY`) live integration smoke test asserting a non-error `Finished` (CI-excluded).

## Wave 2.3 design supplement (proposed — 2026-06-09)

*These decisions extend the ADR for the tool-call loop track. They are proposed resolutions to the six gaps identified in the SPEC gap list. Status: Accepted pending implementation.*

**Loop ownership.** `generate_multi_agent_output_local` runs the agentic loop internally (provider → tool dispatch → provider again). The controller (`app/src/ai/blocklist/controller/response_stream.rs:85-98`) treats the entire loop as a single async future and is not modified. Rationale: the controller only re-enters a conversation via `inject_pending_events_for_request` (`controller.rs:1776`) *after* a stream closes; making it drive per-turn re-entry would require a new controller-level protocol with no clear gain.

**MCP dispatch.** When the provider emits a `CallMcpTool` call, the local loop calls `reconnecting_peer.call_tool(…)` (`app/src/ai/blocklist/action_model/execute/call_mcp_tool.rs:145`) using an `Arc<TemplatableMCPServerManager>` injected at construction time. The result is converted via the same `handle_call_tool_result` logic (`call_mcp_tool.rs:208-279`). Timeout is supplied by the rmcp transport layer; no additional timeout wrapper is added. Tool errors produce error-content tool results and do not abort the loop.

**Shell command integration.** `RunShellCommand` tool calls are dispatched by emitting an `AddMessagesToTask` event (carrying a `message::Message::ToolCall`) and waiting for the result to arrive back via `OrchestrationEventService`. The existing `ShellCommandExecutor` (`shell_command.rs:38`) handles PTY execution, the `MAX_AGENT_DELAY_DURATION = 120 s` cap (`shell_command.rs:56`), and the `BlocklistAIPermissions` gate. The local backend is transparent to the permissions check — it emits the call and the existing infrastructure handles the rest.

**Deferred `ClientActions` variants.** All seven deferred variants are defined; see SPEC §5.2 table. Key decisions: `UpdateTaskSummary`/`UpdateTaskDescription` use deterministic truncation (no secondary LLM call); `ShowSuggestions`, `UpdateTaskServerData`, and `StartNewConversation` are stubbed as empty `ClientActions`; `MoveMessagesToNewTask` is emitted on mid-loop context exhaustion; `RollbackTransaction` is emitted on fatal error when a transaction is open.

**Loop termination.** Six-condition policy in priority order (see SPEC §5.2): natural stop → max turns (`MAX_TOOL_LOOP_TURNS = 32`) → mid-loop context exhaustion → fatal provider error → cancellation → non-fatal tool error (continue). `MAX_TOOL_LOOP_TURNS` is a `const` in `crates/ai/src/local_backend/mod.rs` and is not user-configurable in Wave 2.3.

**Test specification.** Five tests: multi-turn fixture (3 turns, 2 tools), max-turn termination, cancellation, MCP fatal-error (continue), egress audit. See SPEC §5.2 and §9.

## Consequences

- **Positive:** native AI with BYO keys and zero Warp backend; the `CustomEndpoint` path gives local/Ollama "for free."
- **Negative / cost:** porting Warp's server-side request translation client-side is the main engineering effort; codebase-search parity is deferred.
- **Neutral / follow-ups:** tool-call schemas already map closely to Anthropic's tool-use format; a local embedding runtime (e.g. `fastembed` + a local vector store) is a later workstream. `MAX_TOOL_LOOP_TURNS` may be made user-configurable in a later wave.

## Implementation notes (Wave 2.2)

**reqwest as a prod dep in `crates/ai`:** `ProviderError::Network(reqwest::Error)` holds the
`reqwest::Error` type directly, so `reqwest` must be a prod (not dev-only) dependency even though
no adapter stores a raw `reqwest::Client`. The defect intent — no adapter constructs its own
HTTP client, all traffic is gated through `http_client::Client` — is fully met. Migrating
`Network` to `Box<dyn Error>` or `String` is a Wave 2.3 API-break follow-up if desired.

**FieldMask path `"message.agent_output.text"`** in `AppendToMessageContent` is derived from
proto field naming conventions (`app/src/ai/agent/conversation.rs:2852`) and is not validated
by a proto reflection test in Wave 2.2. A sentinel test (`#[ignore]`) exists in
`crates/ai/src/local_backend/mod.rs`; replace it with a real integration test in Wave 2.3.

## References

- `architecture-map.md` §6.
- Source: `server_api/ai.rs:998`; `ai/agent/api/impl.rs:14`; `server_api.rs:1291`; `crates/ai/src/api_keys.rs:23,36`; `app/src/lib.rs:1126`; generated proto `warp.multi_agent.v1.rs:5541`; `app/src/ai/agent/api.rs:135,138`; `app/src/ai/blocklist/controller.rs:2927-3054`; `app/src/server/server_api.rs:410,429-436,470`; `app/src/ai/blocklist/controller/response_stream.rs:85-98,142-162`; `app/src/ai/blocklist/action_model/execute/call_mcp_tool.rs:145-151,208-279`; `app/src/ai/blocklist/action_model/execute/shell_command.rs:38,56`; `app/src/ai/blocklist/permissions.rs:133`; `app/src/ai/blocklist/controller.rs:1776`.
- Related: ADR-0002 (egress), ADR-0004 (auth), ADR-0008 (AI scope), ADR-0011 (MCP).
