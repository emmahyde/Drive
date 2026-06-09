# Wave 4 — Budgets and Metering

*Implementation plan for ADR-0014 enforcement. Audience: a fresh agent with full Xcode available (Metal + GUI runs possible). Assume zero conversation history; all policy is already decided.*

---

## Index

| ID | Task | Size |
|----|------|------|
| 4.1 | [Budget Primitive](#budget-primitive) | L |
| 4.2 | [Subagent Budget Enforcement](#subagent-budget-enforcement) | L |
| 4.3 | [MCP Protocol-Currency Automation](#mcp-protocol-currency-automation) | S |

---

## Prerequisites and Context

**Policy (ADR-0014, Accepted — not re-decided here).** Budgets are a first-class primitive across every token-spender: native agent, MCP sampling, and hosted CLI subagents. Set per-run. Denominated in tokens with $ equivalent shown. On exhaustion Drive hard-stops and requires explicit opt-in to continue — no silent pass, no auto-extend. Per-server consent gates whether an MCP server may sample at all.

**Validated finding (ADR-0014, 2026-06-08).** Native agent budget controls from external CLI vendors are account/monthly-level only, not per-run. Claude Code's `/usage-credits` monthly cap, Codex plan-level limits, pi none. Delegation to native controls is not available. Per-run enforcement for subagents requires Drive-side mechanism. The Agent SDK per-run budget capability is an unconfirmed corpus gap — re-verify at implementation time before building the proxy. If a per-run Agent SDK flag exists and works reliably, skip the proxy for Claude Code and treat the proxy as optional for other agents.

**Standing gate.** The zero-egress audit test (`crates/http_client`) must stay green at every task boundary. The metering proxy (if built in 4.2) must itself route all outbound requests through the `http_client::Client` egress chokepoint (`crates/http_client/src/lib.rs:356`), not construct its own `reqwest::Client`.

**Dependency ordering.**

```
4.1  ⟸  Wave 2 done (LocalMultiAgentBackend exists: crates/ai/src/local_backend/mod.rs)
4.2  ⟸  Track 3.1 done (harness chassis stripped of server coupling, pi harness net-new)
4.3  ⟸  none (GitHub Action, independent)
4.1 sampling gate  coordinates with  wave-3-mcp.md SA1 (Sampling handler)  (ADR-0011 Tier 2: sampling off by default until budget gate is live)
```

---

## Budget Primitive

*ADR-0014 first-class primitive: native agent and MCP sampling metered at Drive's own LLM call.*

### Scope

Every native agent turn and every MCP sampling call is already metered precisely because Drive makes the LLM call itself (`LocalMultiAgentBackend` at `crates/ai/src/local_backend/mod.rs`). This task wires per-run token budgets onto that path, adds the hard-stop opt-in UX between turns, builds the $ conversion table, and provides the consent gate for MCP sampling (coordinating with Wave 3 / ADR-0011 Tier 2).

### Token flow today

1. A provider response arrives as a `ProviderStream` through the adapter chain.
2. The stream terminates with a `ResponseEvent::Finished(StreamFinished)` (SPEC §5.2). The `StreamFinished` proto carries a repeated `token_usage` field — verified at `app/src/ai/blocklist/controller.rs:2918` where it is passed directly to `update_conversation_cost_and_usage_for_request`. In the Wave 2 implementation, `finished_event()` (`crates/ai/src/local_backend/mod.rs:204`) emits `token_usage: vec![]` — the field is present but empty. Filling it with real counts is part of this task.
3. The tool loop lives in `crates/ai/src/local_backend/tool_loop.rs`. `run_tool_loop` runs turns in `'turns: loop` (`tool_loop.rs:134`). Between turns, after `tool_results` are assembled and before the next `backend.stream_request()` call, there is a natural enforcement point where a budget check can abort the loop with a `QuotaLimit` `Reason` in `StreamFinished`.

### Files touched

| File | Change |
|------|--------|
| `crates/ai/src/local_backend/mod.rs` | Add `token_usage` population to `finished_event` helpers; add `BudgetGuard` struct |
| `crates/ai/src/local_backend/tool_loop.rs` | Budget check between turns; emit `QuotaLimit` + `RollbackTransaction` on exhaustion |
| `crates/ai/src/budget.rs` | New: `RunBudget`, `BudgetState`, `PriceTable`, $ conversion logic |
| `crates/ai/src/lib.rs` | `pub mod budget;` |
| `app/src/ai/request_usage_model.rs` | Adapt `AIRequestUsageModel` (`app/src/lib.rs:1296`) for local-mode: replace server-fetch path with local `BudgetState` tracking |
| `app/src/ai/agent/api/local_impl.rs` | Thread `RunBudget` into `run_tool_loop`; read budget from per-run config |
| `app/src/settings/ai.rs` or new `app/src/ai/budget_config.rs` | `RunBudgetConfig`: per-run default + per-invocation override |
| `app/src/ai/mcp/sampling.rs` (new, Wave 3 coord) | Per-server consent flag; route through `BudgetGuard` |

### Approach

#### RunBudget and BudgetState (`crates/ai/src/budget.rs`)

```rust
pub struct RunBudget {
    pub token_limit: u64,      // hard limit for this run
    pub warn_threshold: u64,   // optional: emit warning at N tokens remaining
}

pub struct BudgetState {
    used_input_tokens: u64,
    used_output_tokens: u64,
    budget: Option<RunBudget>,
}

impl BudgetState {
    pub fn record_turn(&mut self, input: u64, output: u64) -> BudgetCheckResult;
    pub fn tokens_used(&self) -> u64;
    pub fn dollars_used(&self, table: &PriceTable, model: &str) -> f64;
}

pub enum BudgetCheckResult {
    Ok,
    Exhausted { used: u64, limit: u64 },
}
```

`BudgetState` is cheap (`Copy`-able numbers). It is threaded into `run_tool_loop` as an `Arc<Mutex<BudgetState>>` so the UI can read the running total while a turn is in flight.

#### PriceTable

Stored as a static `phf::Map<&str, (f64, f64)>` (model-id → ($ per 1M input tokens, $ per 1M output tokens)) in `crates/ai/src/budget.rs`. On first-run, Drive writes a JSON copy to `~/.config/drive/price_table.json` (or `$XDG_CONFIG_HOME/drive/`). An update mechanism is deferred — the table is versioned with a `fetched_at` timestamp; a background task can re-fetch from provider pricing pages in a future wave. For now the compiled-in table covers the models in `crates/ai/src/api_keys.rs:23–36` (OpenAI GPT-4o family, Anthropic Claude 3.x/4.x, Gemini). The table lives in the `ai` crate to keep it warpui-free and testable.

#### Token extraction from provider responses

Each provider adapter (`crates/ai/src/local_backend/anthropic.rs`, `openai.rs`, `google.rs`, `openai_compat.rs`) already parses the SSE stream. Extend each adapter to extract the provider's native usage fields from the terminal chunk:

- **Anthropic:** `"message_delta"` event `usage.input_tokens` + `usage.output_tokens`; also available in `message_start.message.usage`.
- **OpenAI:** `"usage"` field in the final non-`[DONE]` chunk when `stream_options.include_usage: true` is set in the request; add this flag to `openai.rs`.
- **Google:** `usageMetadata.promptTokenCount` + `candidatesTokenCount` in the last stream chunk.

Populate `StreamFinished.token_usage` (`Vec<TokenUsage>` proto) with the extracted counts. The controller already reads this field at `controller.rs:2918` and passes it to `update_conversation_cost_and_usage_for_request` — no controller changes are needed once the field is populated.

#### Enforcement point in the tool loop

Insert the check immediately after `tool_results.push(result_msg)` and before `turn_count += 1` in `crates/ai/src/local_backend/tool_loop.rs` (around `tool_loop.rs:301–303`):

```rust
// Budget check: read cumulative token counts for this turn from the
// BudgetGuard, then check against the run limit.
if let BudgetCheckResult::Exhausted { used, limit } = budget.check() {
    fatal_reason = Some(
        warp_multi_agent_api::response_event::stream_finished::Reason::QuotaLimit(
            warp_multi_agent_api::response_event::stream_finished::QuotaLimit {
                message: format!("Run budget exhausted: {used}/{limit} tokens"),
            },
        ),
    );
    break 'turns;
}
```

`warp_multi_agent_api::response_event::stream_finished::Reason::QuotaLimit` is an existing proto variant — no proto change is needed. The controller's exhaustive match handles it at `app/src/ai/blocklist/controller.rs:2965–2976`, mapping to `RenderableAIError::QuotaLimit { user_display_message: None }` (verified). The existing rendering path surfaces it to the user. A separate `AIApiError::QuotaLimit` match at `controller.rs:2648` handles the stream-error path; the tool loop uses the `Reason` path, not the error path.

#### Opt-in continue UX

The `RenderableAIError::QuotaLimit` rendering path in the blocklist view already shows a banner. Extend it with an "Extend budget" action that:

1. Opens a modal showing tokens used, $ spent, and a token input field with a suggested increment (2× current limit or +50k, whichever is smaller).
2. On confirm, calls `BudgetState::extend(additional_tokens)` and re-issues the last request via the existing conversation-resume path.

This is a WarpUI view change in `app/src/ai/` — exact file depends on where `RenderableAIError::QuotaLimit` is rendered, which is view-coupled and must be verified at implementation time.

#### MCP sampling consent gate

ADR-0011 Tier 2 specifies sampling is off by default, gated by per-server consent (ADR-0014). The consent flag lives alongside the server's `TemplatableMCPServerInstallation` in `cloud_object_models` (the local CRUD layer). When a server requests sampling, the gate checks:

1. Is sampling consent granted for this server? (Default: no.)
2. Is there a remaining run budget?

If either is false, return an MCP error response to the server rather than forwarding to `LocalMultiAgentBackend`. A consent dialog (similar to tool-call permission) fires on first sampling request. This is the primary coordination point with Wave 3 track 3.4 (ADR-0011 Tier 2).

### Test specification

1. **Unit: budget exhaustion emits QuotaLimit** — mock `LocalProviderBackend` that returns a fixed token count per turn; after N turns the `BudgetCheckResult::Exhausted` path fires and the stream emits `Finished(QuotaLimit(...))`. Runs in `crates/ai` (no warpui dep).
2. **Unit: token extraction per adapter** — for each of the four adapters, construct a synthetic SSE fixture that includes provider-native usage fields; assert `StreamFinished.token_usage` is populated with the correct counts. Runs in `crates/ai`.
3. **Unit: PriceTable dollar conversion** — assert `dollars_used` for known model/token count pairs against the compiled-in table. Purely numeric, no I/O.
4. **Unit: BudgetState accumulation** — multiple `record_turn` calls accumulate correctly; `Exhausted` fires at exactly `token_limit`.
5. **Integration (Metal-gated): opt-in continue flow** — full GUI run, agent hits a low budget limit, QuotaLimit banner appears, user extends, run resumes. Requires full Xcode build.
6. **Egress audit stays green** — no additional egress introduced (price table is compiled-in; no network fetch in this wave).

### Done criteria

- `StreamFinished.token_usage` is populated by all four provider adapters on every turn.
- A run with a configured token budget hard-stops at the limit: `run_tool_loop` emits `Finished(warp_multi_agent_api::response_event::stream_finished::Reason::QuotaLimit(...))` followed by `RollbackTransaction`, and the controller renders `RenderableAIError::QuotaLimit` (`controller.rs:2965–2976`).
- The UI opt-in path allows extending the budget and resuming.
- MCP sampling requires per-server consent before forwarding to `LocalMultiAgentBackend`.
- The $ equivalent is shown wherever token counts are displayed.
- Egress audit (`cargo test -p http_client --features test-util`) stays green.
- `cargo test -p ai` green (no warpui dep — most tests runnable without Xcode).

### Size

L — multiple new structs, four adapter changes, UX surface, MCP consent gate.

---

## Subagent Budget Enforcement

*Per-run metering for hosted CLI agents (Claude Code, Codex, pi) whose provider calls Drive does not see directly.*

### Context

Track 3.1 (ADR-0009) strips Warp-server coupling from the harness chassis and adds the pi harness. After 3.1, hosted CLI subagents call their providers directly from a subprocess launched by `ThirdPartyHarness` (`app/src/ai/agent_sdk/driver/harness/`). The env-var injection site is `AgentDriver::new` (`app/src/ai/agent_sdk/driver.rs:588–611`): `build_secret_env_vars`, `task_env_vars`, and `harness_model_env_vars` assemble `resolved_env_vars` which is passed to the PTY and to `build_runner`. The subprocess therefore has full provider credentials and makes outbound LLM calls Drive cannot intercept without a proxy.

### Mechanism comparison

#### Option A: Local metering proxy

Drive spawns a local HTTP proxy (a small Tokio server, a new `crates/drive_proxy` crate). At subprocess launch time, Drive injects:

- `HTTP_PROXY` / `HTTPS_PROXY` → `http://127.0.0.1:<dynamic-port>`
- For providers that support a base-url override: `ANTHROPIC_BASE_URL`, `OPENAI_BASE_URL`, etc. → the proxy address (avoids TLS termination complexity).

The proxy:
1. Forwards requests to the real provider endpoint (through `http_client::Client` — honoring the egress allowlist).
2. Reads the response body to extract token usage (from response JSON — same provider-native fields targeted in task 4.1).
3. Accumulates against the per-run `BudgetState`.
4. On exhaustion: returns a synthetic provider error response (e.g. HTTP 429 with a `{"error": {"type": "budget_exhausted"}}` body) to the subprocess, which causes the CLI to stop the current turn. Drive simultaneously shows the opt-in-to-continue UI.

The proxy is a new `crates/drive_proxy` crate with no warpui dependency. It reuses `http_client::Client` for the upstream leg, satisfying the egress chokepoint invariant (ADR-0002 / SPEC §5.1). It also naturally unifies with the egress allowlist philosophy — the proxy is the enforcement layer for subagent calls, just as `execute_inner` is for Drive's own calls.

**Feasibility per agent:**

| Agent | Base-URL override | HTTP_PROXY | Notes |
|-------|------------------|------------|-------|
| Claude Code | `ANTHROPIC_BASE_URL` (check `claude --help` / anthropic-sdk-python source at implementation time) | yes | Verify at implementation |
| Codex | `OPENAI_BASE_URL` (standard OpenAI SDK env var — well-documented) | yes | Most reliable candidate |
| pi | no SDK published yet; RPC mode TBD | depends on pi harness design | Verify at pi harness implementation |

*Every feasibility claim above is marked verify-at-implementation. The base-url override approach is preferred over HTTP_PROXY because it avoids TLS termination (the proxy speaks plain HTTP on localhost; the provider SDK handles TLS upstream). If a CLI ignores base-url overrides and only honors HTTP_PROXY, a TLS MITM proxy is required — significantly more complex and should be reconsidered.*

#### Option B: Usage-parsing (best-effort, after-the-fact)

After each harness turn (signaled by transcript update or PTY output), parse the agent's usage output:
- Claude Code: parses `~/.claude/projects/.../sessions.jsonl` which records token counts per turn.
- Codex: `exec --json` mode includes usage in the structured output.
- pi: depends on pi harness design.

**Honest tradeoffs vs. Option A:**

| Concern | Option A (proxy) | Option B (usage-parsing) |
|---------|-----------------|--------------------------|
| Enforcement strictness | Hard stop before next API call | After-the-fact; the turn that crosses the limit completes |
| Implementation complexity | High (new crate, TLS question, per-agent env-var verification) | Medium (parser per agent, polling/event-driven) |
| Reliability | Breaks if agent ignores proxy env vars | Breaks if transcript format changes |
| Egress invariant | Inherently satisfied (proxy routes through http_client) | Does not affect egress |
| Alignment with ADR-0014 | Hard stop = strict compliance | After-the-fact = "best-effort" (explicit ADR fallback) |

### Recommendation

**Build Option A (proxy) if the base-url override path is verified for at least two of the three agents; otherwise build Option B initially and plan a proxy for a later sub-wave.**

The verification gate: before writing proxy code, run each agent CLI locally with a test `ANTHROPIC_BASE_URL` / `OPENAI_BASE_URL` pointing to a netcat listener and confirm the CLI actually sends requests there. This is a 15-minute manual test, not a code change. Document the result in this file before proceeding.

If Option A is chosen, the proxy should be designed as follows.

### Option A: Proxy crate design (`crates/drive_proxy`)

```
crates/drive_proxy/
  Cargo.toml          — tokio, hyper (server-side), reqwest via http_client, serde_json
  src/
    lib.rs            — ProxyServer, ProxyConfig, start() → listen addr
    metering.rs       — token extraction per provider; ProxyMeteringSink trait
    budget_gate.rs    — receives BudgetState Arc, returns Allow/Block
    response.rs       — synthetic 429 body builder per provider
```

`ProxyServer::start(config: ProxyConfig) -> (SocketAddr, JoinHandle<()>)`

`ProxyConfig`:
- `upstream_base_url: String` (real provider)
- `budget: Arc<Mutex<BudgetState>>`
- `egress_client: Arc<http_client::Client>` (must be the Drive allowlisted client)

The proxy listens on `127.0.0.1:0` (OS-assigned port). The bound address is injected into the subprocess env after startup.

**env-var injection site.** In `AgentDriver::new` (`app/src/ai/agent_sdk/driver.rs:588–611`), after the existing env-var assembly but before `Arc::new(env_vars)` at `:611`: start the proxy, get the bound address, insert `ANTHROPIC_BASE_URL` / `OPENAI_BASE_URL` (agent-specific, gated on harness type). The `ProxyServer` handle is stored on `AgentDriver` and shut down in cleanup.

**Egress check.** The proxy's upstream leg calls `http_client::Client::execute_inner` — same chokepoint as the rest of Drive. Provider URLs must be in the egress allowlist (they already are as user-configured endpoints per ADR-0002 / SPEC §5.1).

### Option B: Usage-parsing design

If Option A is not viable, implement a per-agent usage parser:

- **Claude Code:** subscribe to `claude_transcript.rs` session updates (already read by the harness at `app/src/ai/agent_sdk/driver/harness/claude_transcript.rs:10,238`). The JSONL format records `usage` per message. After each turn, accumulate and check against `BudgetState`. On exhaustion, send the CLI's interrupt signal (the harness already has a PTY handle) and surface the opt-in UI.
- **Codex:** `codex exec --json` mode (verify at implementation). Parse usage from structured output.
- **pi:** depends on pi harness design (net-new in track 3.1).

Option B enforcement is after-the-fact: the turn that crosses the limit completes. This is explicitly named as a fallback in ADR-0014.

### Files touched (Option A)

| File | Change |
|------|--------|
| `crates/drive_proxy/` | New crate |
| `Cargo.toml` (workspace) | Add `drive_proxy` workspace dep |
| `app/src/ai/agent_sdk/driver.rs` | Start proxy in `new()`; inject env vars; store `ProxyServer` handle; shut down in cleanup |
| `app/src/ai/agent_sdk/driver/harness/claude_code.rs` | No change (env injection is driver-level) |
| `app/src/ai/budget.rs` (from 4.1) | `BudgetState` Arc shared with proxy |

### Test specification

1. **Unit: proxy routes request and extracts tokens** — mock upstream server returning a synthetic provider response; assert extracted token counts match. Runs in `crates/drive_proxy` (no warpui).
2. **Unit: proxy emits 429 on budget exhaustion** — `BudgetState` pre-filled to limit; assert the proxy returns HTTP 429 with synthetic error body rather than forwarding.
3. **Unit: egress client is used, not a bare reqwest** — pass a test client with a `before_request_sent` hook; assert the hook fires for the upstream request.
4. **Integration (Metal-gated): subagent stops on budget** — launch Claude Code / Codex via the harness with a 100-token budget; assert the run terminates with the budget-exhausted UI. Requires full Xcode build and provider credentials.
5. **Verify-at-implementation gate** — manual test documented in WORKLOG: each agent CLI with a dummy base-URL override, confirms requests are redirected. Must pass before proxy code is written.

### Done criteria

- At least two of the three hosted agents (Claude Code, Codex, pi) enforce the per-run budget.
- For agents where base-url override is confirmed, enforcement is hard (stop before next API call).
- For agents where only after-the-fact parsing is viable, enforcement is best-effort (documented).
- The proxy (if built) routes through `http_client::Client` — egress audit stays green.
- Budget state is shared with task 4.1's `BudgetState` — the cross-spender UI shows a unified meter.

### Size

L — new crate or significant new parsing, per-agent verification, UI coordination.

### Open questions

1. Does the Anthropic SDK in Claude Code honor `ANTHROPIC_BASE_URL`? (verify-at-implementation)
2. Does Codex's `OPENAI_BASE_URL` override work in `exec --json` mode? (verify-at-implementation)
3. Does pi expose any structured usage output? (answered when pi harness is designed in track 3.1)
4. If TLS termination is required (HTTP_PROXY path): evaluate `rustls` vs `native-tls` for the proxy's TLS MITM capability and reconsider whether Option B is simpler.

---

## MCP Protocol-Currency Automation

*A scheduled GitHub Action that diffs the MCP spec against Drive's implemented capability set and opens a tracking issue or PR.*

### Scope

ADR-0011 pins "full coverage" to the spec revision current at Wave 3 implementation time. This automation keeps the pin honest after that. It is independent of 4.1 and 4.2.

### Approach

A GitHub Actions workflow at `.github/workflows/mcp-spec-tracker.yml`:

```yaml
on:
  schedule:
    - cron: '0 9 * * 1'   # Monday 09:00 UTC
  workflow_dispatch:

jobs:
  spec-check:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - name: Check MCP spec currency
        uses: anthropics/claude-code-action@...
        with:
          prompt: |
            Compare the current MCP specification (fetch from https://spec.modelcontextprotocol.io/specification/latest/)
            against Drive's implemented capability set documented in docs/adr/0011-mcp-full-protocol.md
            and crates/mcp/src/runtime.rs.
            List any capabilities in the spec that are absent from the implementation.
            If the list is non-empty, open a GitHub issue titled "MCP spec drift: <date>"
            with the diff as the body. If no drift, do nothing.
          github_token: ${{ secrets.GITHUB_TOKEN }}
```

The Claude-based action:
1. Fetches the current MCP spec.
2. Reads `crates/mcp/src/runtime.rs` and `docs/adr/0011-mcp-full-protocol.md` to determine what is implemented.
3. Diffs the two sets.
4. If drift is found, opens a GitHub issue (not a PR — a PR would require code changes the action cannot safely author). The issue body lists the specific missing capabilities with spec section references.

The workflow is intentionally narrow: it only reports drift, it does not attempt to implement missing capabilities. A human reviews the issue and decides whether to schedule implementation.

### Files touched

| File | Change |
|------|--------|
| `.github/workflows/mcp-spec-tracker.yml` | New workflow |

### Done criteria

- Workflow runs on schedule and on `workflow_dispatch`.
- A test manual run (`workflow_dispatch`) produces either a clean "no drift" log or an issue with specific missing capabilities listed.
- Workflow is gated to open at most one issue per week (deduplicated by title or label).

### Size

S — one new workflow file, no code changes.

---

## Risks and Cross-Cutting Notes

**MCP sampling coordination.** ADR-0011 Tier 2 (sampling) must not land before task 4.1's consent gate is live. The budget check in `crates/ai/src/local_backend/tool_loop.rs` is the shared enforcement point. Coordinate merge order: 4.1 merges first, then Wave 3 sampling wiring.

**Price table staleness.** The compiled-in price table will become stale as providers change prices. The Wave 4 design defers a live-fetch mechanism. Document the table's `compiled_at` date in `crates/ai/src/budget.rs` and add a `#[ignore = "Wave 5: price table live-fetch"]` sentinel test to make the debt visible.

**Proxy TLS complexity.** If base-url override is not available for a CLI agent, the HTTP_PROXY path requires TLS termination (MITM). This is a non-trivial trust problem (the proxy must present a cert the agent CLI trusts). If this situation arises for any agent, escalate to Option B (usage-parsing) for that agent rather than shipping a TLS MITM proxy in Drive.

**$ display across spenders.** The cross-spender budget UI (native agent + subagents in a single meter) requires that `BudgetState` from 4.1 and the proxy metering sink from 4.2 write to the same shared state. Design the shared `Arc<Mutex<BudgetState>>` in 4.1 with subagent consumption in mind: a `record_subagent_turn(agent: &str, input: u64, output: u64)` method that the proxy calls, so the UI shows per-spender breakdown.

**Zero-egress invariant.** Confirm with `cargo test -p http_client --features test-util` after every subtask boundary. The proxy crate (if built) must be added to the egress audit's subject set.
