# Wave 3 MCP Implementation Plan

*Covers roadmap tracks 3.3 (MCP config propagation, ADR-0013) and 3.4 (MCP host capabilities, ADR-0011). Self-contained: assumes zero conversation history. Targeted at a fresh agent with full Xcode available.*

## Index

| ID | Task | Size |
|----|------|------|
| [P1](#prompts-wiring) | Prompts wiring | M |
| [R1](#roots-wiring) | Roots wiring | S |
| [S1](#subscription-wiring) | Subscription wiring | M |
| [C1](#import-side-config-propagation) | Import-side config propagation | M |
| [C2](#outbound-config-propagation) | Outbound config propagation | S |
| [E1](#elicitation-ui) | Elicitation UI | L |
| [SA1](#sampling-handler) | Sampling handler | L |

---

## Background and prerequisites

### Repository layout

Rust cargo workspace, `~72` crates. Primary binary `app/`. MCP client lives in `crates/mcp/`; the AI subsystem in `crates/ai/` and `app/src/ai/`. Toolchain Rust 1.92.0 (`rust-toolchain.toml`).

### What is already wired

After connect, `crates/mcp/src/runtime.rs:319-321` calls exactly two capability queries:

```
query_resources_for(capabilities, &server_name, || service.list_all_resources())
query_tools_for(capabilities, &server_name, || service.list_all_tools())
```

The result is stored in `TemplatableMCPServerInfo` (`crates/mcp/src/lib.rs:11`) which carries only `resources: Vec<rmcp::model::Resource>` and `tools: Vec<rmcp::model::Tool>`. No `prompts` field exists yet. The `ClientInfo` sent during handshake (`runtime.rs:451-460`) uses `rmcp::model::ClientCapabilities::default()` — all capabilities advertised as absent.

### rmcp version and API surface

Pinned version: **rmcp 1.6.0** (`Cargo.lock`). The SDK already carries the full protocol surface:

- `Peer<RoleClient>::list_all_prompts` → `Result<Vec<Prompt>, ServiceError>` (`service/client.rs:397`)
- `Peer<RoleClient>::get_prompt(params)` → `GetPromptResult` (`service/client.rs:358`)
- `Peer<RoleClient>::subscribe(params)` / `unsubscribe(params)` (`service/client.rs:363-364`)
- `Peer<RoleClient>::notify_roots_list_changed()` (`service/client.rs:371`)
- `ClientHandler::list_roots` — server-to-client request, handled by the `ClientHandler` trait (`handler/client.rs:102`)
- `ClientHandler::create_message` — sampling, server-to-client (`handler/client.rs:92`)
- `ClientHandler::create_elicitation` — elicitation, server-to-client (`handler/client.rs:165`)
- `ClientCapabilities` has `roots`, `sampling`, `elicitation` fields (`model/capabilities.rs:260-279`)
- Notification hooks: `on_resource_updated`, `on_resource_list_changed`, `on_tool_list_changed`, `on_prompt_list_changed` (`handler/client.rs:55-65`)

No rmcp upgrade is required; all needed methods exist in 1.6.0.

### Config files already known to Drive

`MCPProvider` enum (`app/src/ai/mcp/mod.rs:494-538`) already enumerates four providers:

| Provider | Home config | Project config |
|----------|-------------|----------------|
| `Warp` | `~/.warp/.mcp.json` | `.warp/.mcp.json` |
| `Claude` | `~/.claude.json` | `.mcp.json` |
| `Codex` | `~/.codex/config.toml` | `.codex/config.toml` |
| `Agents` | `~/.agents/.mcp.json` | `.agents/.mcp.json` |

The file watcher (`app/src/ai/mcp/file_mcp_watcher.rs`) already watches `warp_managed_mcp_config_path()` (`app/src/warp_managed_paths_watcher.rs:77`). `ParsedTemplatableMCPServerResult::from_config_file_json` (`app/src/ai/mcp/parsing.rs:239`) can parse `mcpServers`-keyed JSON. Codex TOML is written via `toml_edit` in `codex.rs:705`; Claude JSON is serialized via `serialize_claude_mcp_config` (`claude_code.rs:812`). The propagation fan-out mechanism — harnesses writing each client's config at launch — already exists: `prepare_codex_config_toml` (`codex.rs:656`) and the Claude `--mcp-config` temp-file path (`claude_code.rs:307-316`).

### Persistence

MCP server entries live in `mcp_server_installations` (`crates/persistence/src/schema.rs:206`) keyed by UUID. The `mcp` cloud-object family (`architecture-map.md §9`) persists server configs locally via `CloudModel`. Per-server consent (new in this plan) needs a new column or table added alongside `mcp_server_installations` (see [[#Sampling handler]]).

### Context assembly

The native agent's context is assembled in `app/src/ai/block_context.rs` and related modules (map §6). MCP tools are included at context assembly time. Subscriptions (track [[#Subscription wiring]]) must invalidate the cached tool/resource list held in `TemplatableMCPServerInfo` so the next context assembly picks up fresh data.

### Dependency ordering

```
P1, R1, S1  ──────────────────────── can start immediately (Wave 3 start)
C1          ──────────────────────── can start immediately (import side only; C2 needs 3.1 clients)
C2          ──────────────── ⟸ needs 3.1 (harness chassis, track 3.1, not this plan)
E1          ──────────────── ⟸ can start after P1/R1/S1 stabilize; needs new UI surface
SA1         ──────────────── ⟸ E1 done + Wave 2 done (LocalMultiAgentBackend) + consent table (C1 or SA1)
```

Sampling's budget gate (ADR-0014, Wave 4) can be approximated conservatively: hard-code a `MAX_SAMPLING_TOKENS_PER_RUN = 10_000` constant in `crates/ai/src/local_backend/mod.rs` if Wave 4 has not landed by the time SA1 is implemented. Replace with the ADR-0014 budget primitive when Wave 4 lands.

### Zero-egress gate

The audit test (SPEC §5.1, §9) must stay green throughout. MCP endpoints are allowlisted-by-design because they are user-configured (`architecture-map.md §5`). No task in this plan introduces new outbound hosts.

---

## Prompts wiring

*Tier 1. Wire `prompts/list` + `prompts/get` into the server startup flow and surface prompts as palette entries alongside skills.*

### Scope

Files touched:
- `crates/mcp/src/lib.rs` — add `prompts: Vec<rmcp::model::Prompt>` field to `TemplatableMCPServerInfo`; add `prompts()` accessor
- `crates/mcp/src/runtime.rs` — add `query_prompts_for` (mirrors `query_tools_for` pattern at `:506`); call it at `:321`; update `TemplatableMCPServerInfo { … }` constructor at `:323`
- `crates/mcp/Cargo.toml` — no change needed; `rmcp` already has `list_all_prompts`
- `app/src/ai/mcp/` — expose prompt list through `TemplatableMCPServerManager` (wherever `tools()` / `resources()` are exposed); wire `get_prompt` dispatch
- `app/src/ai/skills/` or command palette — surface each `Prompt` as an invocable entry (see approach below)
- `crates/mcp/src/runtime.rs:451` — update `make_client_info` to advertise `prompts` in `ClientCapabilities` (no field needed for prompts on the client side per spec — only `roots`/`sampling`/`elicitation` are client capabilities; leave `ClientCapabilities` as default for prompts)

### Approach

**Step 1 — `query_prompts_for`.** Add to `runtime.rs` immediately after `query_tools_for`:

```rust
async fn query_prompts_for<F, Fut>(
    capabilities: Option<&rmcp::model::ServerCapabilities>,
    server_name: &str,
    list_prompts: F,
) -> Vec<rmcp::model::Prompt>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<Vec<rmcp::model::Prompt>, rmcp::ServiceError>>,
{
    if !capabilities.is_some_and(|c| c.prompts.is_some()) {
        return Vec::new();
    }
    match list_prompts().await {
        Ok(result) => result,
        Err(err) => {
            log::warn!("Failed to list prompts for MCP server '{server_name}': {err}");
            Vec::new()
        }
    }
}
```

Call it at `runtime.rs:321`:

```rust
let prompts =
    query_prompts_for(capabilities, &server_name, || service.list_all_prompts()).await;
```

Add `prompts` to the `TemplatableMCPServerInfo { … }` literal at `:323`.

**Step 2 — `TemplatableMCPServerInfo`.** Add `prompts: Vec<rmcp::model::Prompt>` field to the struct at `lib.rs:11`; add `pub fn prompts(&self) -> &Vec<rmcp::model::Prompt>` accessor.

**Step 3 — palette surfacing.** MCP prompts surface as invocable palette entries using the same surface ADR-0010 gives skills (SPEC §5.5). Concrete wiring:
- In `TemplatableMCPServerManager` (wherever tools are exposed to the palette / command search), add a `list_prompts()` method that aggregates prompts across all connected servers.
- Each `Prompt` becomes a palette entry. When invoked, call `peer.get_prompt(GetPromptRequestParams { name, arguments })` and inject the resulting messages into the agent context as system/user turns (per the MCP spec `GetPromptResult` contract).
- Argument collection: if `Prompt.arguments` is non-empty, show a lightweight argument-entry form before dispatching `get_prompt`. For Wave 3, a simple modal text field per argument suffices; this shares UI infrastructure with [[#Elicitation UI]] if that lands first.

**Step 4 — `PromptListChanged` notification.** In the `ClientHandler` implementation (wherever Drive's client handler is defined — search `impl ClientHandler` in `app/src/ai/mcp/`), override `on_prompt_list_changed` to call `service.list_all_prompts()` and update the cached `prompts` vec in `TemplatableMCPServerInfo`. This keeps the palette fresh without a restart.

### Test spec

1. **Unit — `query_prompts_for`.** Mirror the existing `query_tools_for` tests in `crates/mcp/src/runtime_tests.rs`: verify gate fires when `prompts` capability absent; verify fail-soft on `ServiceError`; verify list is stored.
2. **Integration — palette entry.** Construct a mock rmcp server advertising `prompts` with one entry `{ name: "greet", arguments: [{ name: "name", required: true }] }`. Assert the palette lists it; invoke it with argument `"world"`; assert `get_prompt` is called and the returned messages appear in agent context.
3. **`PromptListChanged` test.** Fire a `PromptListChanged` notification on the mock; assert the cached list is re-fetched and updated.
4. **Egress audit stays green.**

### Done criteria

- `cargo test -p mcp` passes.
- A connected server advertising `prompts` shows its prompts in the palette; `get_prompt` is dispatched on invocation.
- A server not advertising `prompts` produces no palette entries and no startup error.

---

## Roots wiring

*Tier 1. Advertise `roots` capability and respond to `roots/list` server requests with Drive's project/workspace context.*

### Scope

Files touched:
- `crates/mcp/src/runtime.rs:451` — update `make_client_info` to include `roots` in `ClientCapabilities`
- `app/src/ai/mcp/` — implement `list_roots` on the `ClientHandler` for Drive's connected service
- `app/src/ai/mcp/` — call `notify_roots_list_changed()` when the active project/workspace changes

### Approach

**Step 1 — advertise capability.** In `make_client_info` (`runtime.rs:451`):

```rust
fn make_client_info() -> rmcp::model::ClientInfo {
    rmcp::model::ClientInfo::new(
        rmcp::model::ClientCapabilities {
            roots: Some(rmcp::model::RootsCapabilities::default()),
            ..Default::default()
        },
        rmcp::model::Implementation::new(
            warp_core::channel::ChannelState::app_id().to_string(),
            warp_core::channel::ChannelState::app_version()
                .map(|v| v.to_string())
                .unwrap_or_default(),
        ),
    )
}
```

The `ClientCapabilitiesBuilder` API exists in rmcp 1.6.0 (`model/capabilities.rs:508-517`) but is generated by the `builder!` macro, which is gated on `#[cfg(any(feature = "server", feature = "macros"))]` (`capabilities.rs:507`). Drive's `mcp` crate enables neither feature (`crates/mcp/Cargo.toml:20,35`), so the builder is unavailable. Use the struct literal directly. `ClientCapabilities` and `RootsCapabilities` are public structs with `Default` impls (`capabilities.rs:260`, `capabilities.rs:43`-area) — no feature gate.

**Step 2 — implement `list_roots`.** Drive's `ClientHandler` impl must override `list_roots` to return the current project roots. Root population logic:
- Start with the active terminal's working directory (already available in the agent context assembly path — `block_context.rs`).
- If the cwd is inside a git repo, include the repo root as a `Root { uri: "file:///…", name: Some("…") }`.
- If a project is open (Drive project model), include its root.

The result is a `ListRootsResult { roots: Vec<Root> }`. Fail-soft: if the cwd is unavailable, return an empty list.

**Step 3 — `notify_roots_list_changed`.** When the active terminal's cwd changes or a new project opens, call `peer.notify_roots_list_changed()` on all connected servers. Wire this into the existing cwd-change event path in `app/src/terminal/`.

### Test spec

1. **Unit — `list_roots` returns cwd root.** Mock terminal context with a fixed cwd; assert `list_roots` returns a single root with the matching URI.
2. **Unit — `notify_roots_list_changed` fires on cwd change.** Mock peer; fire a cwd-change event; assert `notify_roots_list_changed` was called.
3. **Capability advertisement.** Assert `ClientInfo` produced by `make_client_info` has `capabilities.roots.is_some()`.

### Done criteria

- `make_client_info` advertises `roots`.
- A server that calls `roots/list` receives Drive's current project/cwd roots.
- Roots update live when the cwd changes.
- `cargo doc -p rmcp` builds without errors with the features enabled in `crates/mcp/Cargo.toml`; confirm `ClientCapabilities`, `RootsCapabilities`, and their `Default` impls are documented and accessible without the `server` or `macros` feature.

---

## Subscription wiring

*Tier 1. Wire `resources/subscribe` so server-pushed `ResourceUpdated` notifications invalidate and refresh the context cache.*

### Scope

Files touched:
- `crates/mcp/src/lib.rs` — add a `subscribed_resource_uris: HashSet<String>` field to `TemplatableMCPServerInfo` (or manage subscriptions on the `TemplatableMCPServerManager` level)
- `crates/mcp/src/runtime.rs` — after `query_resources_for`, subscribe to each returned resource if the server advertises `resources.subscribe` capability
- `app/src/ai/mcp/` — in the `ClientHandler` impl, override `on_resource_updated` to re-fetch the updated resource and update the cached `resources` vec; emit an invalidation event so the next context assembly call picks up fresh data

### Approach

**Step 1 — subscribe at startup.** After `query_resources_for` at `runtime.rs:320`, if `capabilities.resources.is_some_and(|r| r.subscribe.unwrap_or(false))`:

```rust
for resource in &resources {
    let _ = service.subscribe(SubscribeRequestParams { uri: resource.uri.clone() }).await;
}
```

Store subscribed URIs.

**Step 2 — `on_resource_updated` handler.** Override `on_resource_updated` in Drive's `ClientHandler` impl:
1. Find the resource by URI in the cached `resources` vec.
2. Fetch fresh content via `service.read_resource(ReadResourceRequestParams { uri })`.
3. Update the cache.
4. Signal context invalidation via a `ModelContext::emit` or equivalent WarpUI event so the agent context builder re-assembles on the next request.

**Step 3 — `on_resource_list_changed` handler.** Override `on_resource_list_changed` to call `service.list_all_resources()` and replace the cached `resources` vec entirely. Re-subscribe to any newly-added resources.

**Context invalidation target.** Map §6 documents that MCP tools (and resources) are assembled into context in `app/src/ai/block_context.rs` and related modules. The invalidation signal must cause the next call to `generate_multi_agent_output_local` to re-query `TemplatableMCPServerManager` for the updated resource list. The simplest implementation: a `last_resource_update: std::time::Instant` timestamp on `TemplatableMCPServerInfo` that context assembly checks — if newer than the last assembled context, reassemble.

### Test spec

1. **Subscribe-at-startup test.** Mock server advertises `resources.subscribe = true` with one resource. Assert `subscribe(uri)` is called during `connect_server`.
2. **`on_resource_updated` test.** Deliver a `ResourceUpdated` notification; assert the cached resource is refreshed and the invalidation event fires.
3. **`on_resource_list_changed` test.** Deliver a `ResourceListChanged` notification; assert `list_all_resources` is called and re-subscription runs for new entries.
4. **No subscribe when server does not advertise it.** Assert no `subscribe` call is made for a server with `resources.subscribe = None`.

### Done criteria

- Subscription calls are made at startup for subscribable resources.
- `ResourceUpdated` notifications refresh the cache and trigger context invalidation.
- Egress audit stays green.

---

## Import-side config propagation

*Track 3.3, import side. On first run, discover and import each hosted client's existing MCP servers into Drive's registry. Can start before track 3.1 (hosted clients) because it only reads external files.*

### Scope

Files touched:
- `app/src/ai/mcp/mod.rs` — add `import_from_external_providers` function
- `app/src/ai/mcp/parsing.rs` — extend `from_config_file_json` for Codex TOML format (currently only handles JSON; Codex uses `~/.codex/config.toml`)
- `app/src/ai/mcp/file_based_manager.rs` — add first-run import gate (persisted flag in `mcp_server_installations` or a settings key)
- `crates/persistence/src/schema.rs` — no new table needed; use the existing `mcp_server_installations` table; add an `imported_from` nullable text column via a new migration

### Approach

**Step 1 — Codex TOML parser.** `~/.codex/config.toml` uses a `[mcp_servers]` TOML table. Add `ParsedTemplatableMCPServerResult::from_codex_toml(toml_str: &str)` to `parsing.rs`. Use the `toml` crate (already pulled in via `toml_edit` in the workspace). The Codex format uses keys matching the `JSONMCPServer` shape (`command`, `args`, `env`). *Mark as verify-at-implementation: the exact field names must be confirmed against the live Codex config schema when the task executes.*

**Step 2 — `import_from_external_providers`.** In `mod.rs`:

```rust
pub async fn import_from_external_providers(
    existing_server_names: &HashSet<String>,
) -> Vec<ImportedMCPServer> { … }
```

For each `MCPProvider` variant (Claude, Codex, Agents):
1. Resolve `home_config_file_path(provider)` (`mod.rs:486`).
2. Read the file if present.
3. Parse with the appropriate parser (`from_config_file_json` for JSON, `from_codex_toml` for Codex).
4. For each parsed server not already in `existing_server_names`, produce an `ImportedMCPServer { server, source_provider }`.

**Step 3 — first-run gate.** In `FileBasedMCPManager`, add a `has_run_import` flag persisted as a Drive settings key (or as a marker row in `mcp_server_installations`). On startup:
1. If flag not set, call `import_from_external_providers`.
2. For each imported server, surface a non-blocking notification ("X MCP servers from Claude Code were discovered — review and approve"). Store them with `restore_running = false` so they don't auto-start until the user approves.
3. Set the flag.

**Step 4 — merge rule.** Drive's registry wins on conflict (same server name): the imported entry is surfaced for review but does not overwrite an existing Drive-managed entry. An imported server is never silently dropped — it is always surfaced.

**Re-sync path.** When a server is added directly in an external client after import, Drive detects it via the file watcher (`file_mcp_watcher.rs:180`) already watching Warp's config path. Extend the watcher to also watch the external provider paths (Claude's `~/.claude.json`, Codex's `~/.codex/config.toml`) and surface a "new server detected in Claude Code — add to Drive?" notification.

### Test spec

1. **JSON import test.** Write a temp `~/.claude.json` with two `mcpServers` entries; call `import_from_external_providers`; assert both appear in the result.
2. **Codex TOML import test.** Write a temp `~/.codex/config.toml` with an `[mcp_servers]` entry; assert it is parsed and returned.
3. **Conflict test.** Pre-populate the Drive registry with a server named `"my-server"`; import a Claude config that also has `"my-server"` with different args; assert Drive's version is not overwritten and the imported entry is surfaced for review.
4. **First-run gate test.** Assert that `import_from_external_providers` is called exactly once; on second startup the flag prevents re-import.
5. **Empty/missing file test.** Assert no error and empty result when external config files are absent.

### Done criteria

- On first Drive launch after a machine with Claude Code / Codex MCP configs: imported servers appear in the review surface.
- Drive's existing servers are not overwritten by imported entries.
- The import flag prevents re-import on subsequent launches.

---

## Outbound config propagation

*Track 3.3, propagation side. Drive writes its merged registry into each hosted client's native config at harness launch. Depends on track 3.1 (harness chassis) being available.*

*This is the smaller of the two 3.3 tasks; most of the plumbing already exists.*

### Scope

Files touched:
- `app/src/ai/agent_sdk/driver/harness/claude_code.rs` — the `--mcp-config` path already writes a temp file via `serialize_claude_mcp_config` (`claude_code.rs:307-316`); change the input source from the per-task resolved servers to Drive's full merged registry
- `app/src/ai/agent_sdk/driver/harness/codex.rs` — `prepare_codex_config_toml` (`codex.rs:656`) already writes `~/.codex/config.toml` with MCP servers; change the input to Drive's merged registry
- `app/src/ai/mcp/file_based_manager.rs` — add `all_servers_for_propagation()` method that returns the merged user-level + project-level server list

### Approach

**Step 1 — `all_servers_for_propagation`.** In `FileBasedMCPManager`, add a method that returns all Drive-managed servers as `HashMap<String, JSONMCPServer>`, merging user-level (from `~/.warp/.mcp.json`) and project-level (from `.warp/.mcp.json`). Project-level wins on conflict within Drive's own registry.

**Step 2 — Claude harness.** Replace the per-task `resolved_mcp_servers` passed to `serialize_claude_mcp_config` with the output of `all_servers_for_propagation()`. The temp file approach at `claude_code.rs:307` is already correct; the only change is the data source.

**Step 3 — Codex harness.** Replace the per-task `resolved_mcp_servers` in `prepare_codex_config_toml` (`codex.rs:705`) with `all_servers_for_propagation()`.

**Step 4 — live propagation.** When `FileBasedMCPManager` adds or removes a server while a harness is running, re-write the client's config file and send SIGHUP (Claude Code) or use the Codex hot-reload mechanism if available. *Mark as verify-at-implementation: confirm whether Claude Code and Codex pick up config file changes live or require restart.*

### Test spec

1. **Round-trip test.** Add two servers to Drive's registry; launch a mock Claude harness; assert the `--mcp-config` JSON contains both servers.
2. **Codex propagation test.** Same scenario; assert `~/.codex/config.toml` contains the servers under `[mcp_servers]`.
3. **Project-level override test.** User-level registry has server `"A"`; project-level overrides it; assert propagated config uses the project-level version.

### Done criteria

- Every harness launch receives Drive's full merged MCP registry.
- Adding a server in Drive's UI propagates to all active harnesses.

---

## Elicitation UI

*Tier 2. Implement `ClientHandler::create_elicitation` with a native modal/inline form surface.*

### Scope

Files touched:
- `app/src/ai/mcp/` — implement `create_elicitation` on Drive's `ClientHandler`
- New UI module `app/src/ai/mcp/elicitation_view.rs` (or under `app/src/terminal/view/`) — native WarpUI elicitation form
- `crates/mcp/src/runtime.rs:451` — update `make_client_info` to advertise `elicitation` capability via a `ClientCapabilities` struct literal

### Approach

rmcp 1.6.0 defines two elicitation forms (`handler/client.rs:143-165`):
- `FormElicitationParam { message, requested_schema }` — collect structured data according to a JSON Schema
- `UrlElicitationParam { message, url, elicitation_id }` — open a URL for the user to complete (OAuth-style)

**Step 1 — advertise capability.** Update `make_client_info` at `runtime.rs:451` to include `elicitation` in `ClientCapabilities`:

```rust
rmcp::model::ClientCapabilities {
    elicitation: Some(rmcp::model::ElicitationCapability::default()),
    ..Default::default()
}
```

The `ClientCapabilitiesBuilder` and its `enable_elicitation()` method are generated by the `builder!` macro in rmcp 1.6.0 (`model/capabilities.rs:508-517`), but the macro invocation is gated on `#[cfg(any(feature = "server", feature = "macros"))]` (`capabilities.rs:507`). Drive's `mcp` crate enables neither (`crates/mcp/Cargo.toml:20,35`). Use the struct literal. `ElicitationCapability` is a public struct with a `Default` impl (`model/capabilities.rs:276`) — no feature gate. When both roots and elicitation are advertised together, combine them in a single `ClientCapabilities { roots: Some(…), elicitation: Some(…), ..Default::default() }` literal.

**Step 2 — `FormElicitationParam` handler.** Drive must pause the tool call that triggered elicitation, present a native form to the user, collect input, and return `CreateElicitationResult { action, content, meta }`.

The native form renders each field from `requested_schema` as a labeled input. Supported schema types for Wave 3: `string`, `boolean`, `integer`, `number`, `enum` (string with `enum` constraint). Unsupported schema types → decline with `action: ElicitationAction::Decline` and an explanatory message logged to the MCP server output panel.

WarpUI integration: show the form as a blocking modal (using the existing modal infrastructure in `app/src/terminal/view/` — precedent: confirmation dialogs). The `create_elicitation` handler must be `async` and co-operatively yield to the WarpUI event loop; use a `oneshot` channel to bridge the async handler to the UI response.

**Step 3 — `UrlElicitationParam` handler.** Open the URL in the system browser via `open::that(url)` (the `open` crate; verify it is in the workspace or add it). Return `action: ElicitationAction::Accept` immediately — the user completes the flow in the browser, and Drive receives the completion via the `ElicitationCompletionNotification` (`handler/client.rs:241`). Override `on_url_elicitation_notification_complete` to log completion and unblock any waiting context.

**Step 4 — decline default.** When no UI is available (e.g., running headless or the user explicitly cancels), return `action: ElicitationAction::Cancel`. Never block indefinitely.

### Test spec

1. **Form elicitation — string field.** Mock server sends `FormElicitationParam` with a single `string` field. Programmatically inject a response via the oneshot channel. Assert `CreateElicitationResult { action: Accept, content: Some(…) }` is returned.
2. **Form elicitation — unsupported schema.** Mock server sends an unsupported schema type. Assert the handler returns `Decline` without panicking.
3. **URL elicitation.** Mock server sends `UrlElicitationParam`. Assert `open::that(url)` is called and `Accept` is returned immediately.
4. **Capability advertisement.** Assert `ClientInfo.capabilities.elicitation.is_some()`.
5. **Cancel path.** Simulate the user pressing cancel in the modal. Assert `Cancel` is returned and the server is not left waiting.

### Done criteria

- Servers advertising `elicitation` can successfully collect string/boolean/integer/enum input from the user via a native modal.
- URL-based elicitation opens the system browser.
- A server that sends an elicitation when no session is active receives `Decline`.
- `cargo doc -p rmcp` builds without errors with the features in `crates/mcp/Cargo.toml`; confirm `ElicitationCapability` and its `Default` impl are accessible without the `server` or `macros` feature.

---

## Sampling handler

*Tier 2. Implement `ClientHandler::create_message` routing server sampling requests through `LocalMultiAgentBackend`, off by default, consent-gated, budget-capped.*

*Depends on: [[#Elicitation UI]] (consent flow shares the modal infrastructure); Wave 2 complete (`LocalMultiAgentBackend` at `crates/ai/src/local_backend/` exists and is functional).*

### Scope

Files touched:
- `crates/persistence/src/schema.rs` — new `mcp_server_consent` table (Diesel migration)
- `app/src/ai/mcp/consent.rs` (new) — consent persistence and query
- `app/src/ai/mcp/` — implement `create_message` on Drive's `ClientHandler`
- `crates/mcp/src/runtime.rs:451` — update `make_client_info` to advertise `sampling` in `ClientCapabilities` **only when a server has been granted consent**
- `crates/ai/src/local_backend/mod.rs` — add `MAX_SAMPLING_TOKENS_PER_RUN` constant (conservative default until Wave 4 budget primitive lands)

### Per-server consent model

Consent is persisted in a new `mcp_server_consent` table:

```sql
CREATE TABLE mcp_server_consent (
    server_installation_id TEXT NOT NULL PRIMARY KEY
        REFERENCES mcp_server_installations(id),
    sampling_allowed INTEGER NOT NULL DEFAULT 0,       -- 0 = denied, 1 = allowed
    consent_granted_at TIMESTAMP,
    consent_token_limit INTEGER                        -- per-run token cap; NULL = use global default
);
```

`mcp_server_installations.id` is `TEXT` (`schema.rs:207`); the `REFERENCES` clause enforces referential integrity at the SQLite layer. Diesel's schema inference does not generate FK constraints — they must appear explicitly in the migration SQL.

Consent is per server installation (UUID), not per server name. A server is granted consent via an explicit user action in the MCP server management UI (a toggle in the server's settings panel). Default: denied.

### Approach

**Step 1 — migration.** Add a Diesel migration in `crates/persistence/` creating `mcp_server_consent`. Add the table to `schema.rs`. Implement `ConsentStore` in `app/src/ai/mcp/consent.rs` with two methods:
- `fn is_sampling_allowed(server_id: &Uuid, ctx: &…) -> bool`
- `fn grant_sampling(server_id: &Uuid, token_limit: Option<i32>, ctx: &mut …)`

**Step 2 — `create_message` handler.** In Drive's `ClientHandler` impl:

```rust
async fn create_message(
    &self,
    params: CreateMessageRequestParams,
    context: RequestContext<RoleClient>,
) -> Result<CreateMessageResult, McpError> {
    // 1. Identify the requesting server by its installation ID.
    // 2. Check consent via ConsentStore::is_sampling_allowed.
    //    If denied → return McpError::request_failed("sampling not permitted for this server").
    // 3. Check token budget: sum params.max_tokens against remaining budget.
    //    If over budget → return McpError::request_failed("token budget exceeded").
    // 4. Route to LocalMultiAgentBackend::sample(params).
    // 5. Track token usage.
    // 6. Return CreateMessageResult.
}
```

**Step 3 — token budget gate.** Until Wave 4's budget primitive lands, use a module-level constant `MAX_SAMPLING_TOKENS_PER_RUN: u32 = 10_000` in `crates/ai/src/local_backend/mod.rs`. Track per-run usage in a `Arc<AtomicU32>` injected alongside the `LocalMultiAgentBackend`. When Wave 4 lands, replace this with the ADR-0014 budget primitive — the injection point is the same.

**Step 4 — `LocalMultiAgentBackend::sample`.** Add a `sample(params: CreateMessageRequestParams) -> Result<CreateMessageResult, …>` method to `LocalMultiAgentBackend`. This translates `CreateMessageRequestParams` (which carries `messages: Vec<SamplingMessage>`, `model_preferences`, `max_tokens`, `system_prompt`) into a provider-native request using the existing provider adapter infrastructure, runs a single non-streaming completion, and returns `CreateMessageResult { role: "assistant", content: … }`.

**Step 5 — capability advertisement.** `make_client_info` at `runtime.rs:451` must advertise `sampling` only when at least one connected server has consent. Practically: advertise it always (the server may not know whether consent will be granted) and enforce at the handler level. *Alternatively: always advertise and rely on the handler returning `method_not_found` for denied servers — this is simpler and matches how elicitation's default `decline` works. Use this approach.*

**Step 6 — consent UI.** Add a "Allow sampling" toggle in the MCP server settings panel. When toggled on, show a consent dialog: "This MCP server will be able to ask Drive to make LLM calls on its behalf, consuming tokens from your provider account. Allow?" with a configurable per-run token limit field. Store via `ConsentStore::grant_sampling`.

### Test spec

1. **Consent-denied path.** Call `create_message` for a server without consent; assert `McpError` with the denied message is returned; assert no LLM call is made.
2. **Consent-granted round-trip.** Grant consent; call `create_message` with a mock `LocalMultiAgentBackend`; assert `CreateMessageResult` is returned with the assistant turn.
3. **Budget exceeded.** Grant consent with `token_limit = 100`; call `create_message` with `max_tokens = 200`; assert budget-exceeded error is returned.
4. **Token tracking.** Make two sampling calls totalling 80 tokens; assert the per-run counter increments correctly; a third call exceeding 10_000 total is rejected.
5. **Consent persistence.** Grant consent; simulate restart (`ConsentStore` reloads from SQLite); assert `is_sampling_allowed` returns true.
6. **Capability advertisement.** Assert `make_client_info` includes `sampling` in `ClientCapabilities`.
7. **Egress audit stays green.** No new hosts reachable beyond the user's configured LLM provider.

### Done criteria

- No MCP server can trigger an LLM call without explicit user consent.
- Consent and per-run token limits persist across restarts.
- `LocalMultiAgentBackend::sample` correctly translates `CreateMessageRequestParams` to the active provider.
- The conservative `MAX_SAMPLING_TOKENS_PER_RUN = 10_000` default hard-stops runaway sampling until Wave 4 lands.

---

## Risks and open questions

**Config format verification (C1).** The Codex `~/.codex/config.toml` MCP server schema must be confirmed against the live Codex binary at implementation time. The field names used in `prepare_codex_config_toml` (`codex.rs:705`) are the write-side ground truth; use those as the read-side reference.

**`ClientCapabilities` builder API.** `enable_roots` is confirmed at `model/capabilities.rs:533`; `enable_elicitation` at `:554`. Verify `enable_sampling` exists before SA1 starts — if absent, construct `ClientCapabilities { sampling: Some(SamplingCapability {}), ..Default::default() }` directly.

**Context invalidation mechanism for subscriptions.** The exact WarpUI event path for signaling context reassembly from inside a `ClientHandler` notification must be mapped before S1 starts. The `ModelContext::emit` pattern used elsewhere in `app/src/ai/` is the expected approach; confirm with a quick grep of the context assembly call path.

**Live harness config propagation (C2).** Whether Claude Code and Codex pick up `--mcp-config` or `config.toml` changes without restart is unconfirmed. If live reload is unavailable, propagation only takes effect on the next harness launch, which is acceptable for Wave 3.

**Wave 4 budget integration point.** SA1 defines a clean injection point (`Arc<AtomicU32>` per-run counter + constant) that Wave 4 replaces with the ADR-0014 budget primitive. The interface must be designed so Wave 4 can swap the implementation without changing the `create_message` handler.

**Server-side MCP (Drive as server).** Out of scope per ADR-0011. Do not implement.
