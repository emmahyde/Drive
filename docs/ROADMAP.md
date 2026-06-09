# Drive — Implementation Roadmap

*High-level build ordering, optimized for dependency chains and parallelism. This is the **ordering** view; the PRD §8 phases are the **scope** view, and the ADRs hold the **decisions**. Keep them in sync.*

## How to read this

- **Waves** are sequential barriers: don't start a wave's dependent tracks until the prior wave's **gate** is met.
- Tracks marked **∥** run **in parallel** (independent crates/seams/owners).
- **⟸ needs X** marks a hard dependency edge.
- Each track cites the ADR that decided it.
- **Standing gate:** the zero-egress **audit test** (ADR-0002) must stay green from Wave 1 onward — it's the definition-of-done check for anything touching the network.

## The critical path (the spine)

```
0.1 build/rebrand → 1.2 auth→local-user → 2.1 LocalAIClient → 2.3 stream/tool-loop → 2.4 network gut
```

Keep that chain staffed continuously; everything else is scheduled to fill in around it.

---

## Wave 0 — Baseline & guardrail
*Mostly sequential; 0.1 gates everything.*

- **0.1 Fork & rebrand** — clone → Drive, strip Warp trademarks/branding, get the OSS build (`warp-oss` equivalent) compiling & running on macOS/Metal. [ADR-0001, 0007] — *prerequisite for all.*
- **0.2 ∥ Egress guardrail** — install the allowlist chokepoint at `http_client::execute_inner` + the zero-egress audit test (default-deny, starts red). [ADR-0002] — *this test gates every later wave.*
- **0.3 ∥ Close the sync-map gap** — re-run the cloud-sync investigation (the one map that never landed). [ADR-0006] — *prerequisite for 1.3.*

**Gate:** Drive builds & runs on macOS; the audit test exists (red); sync internals mapped.

---

## Wave 1 — The Strip → offline, zero-egress (P0)
*Four parallel tracks, each verified by the 0.2 audit test as it lands.*

- **1.1 ∥ Telemetry & crash** — no-op `record_event`; drop Sentry/RudderStack Cargo features + the log bridge. [ADR-0005] — independent.
- **1.2 ∥ Auth → local user** — stub `AuthState` to a permanent local user, drop the AI account-gate, remove firebase auth paths. [ADR-0004] — *on the critical path; unblocks native AI.*
- **1.3 ∥ Cloud sync & Drive** — remove the sync **transport** only (`cloud_object_client`, `SyncQueue`, the `ObjectClient` graphql path, RTC); **keep** the local cloud-object CRUD crates + `CloudModel`; drop cloud-keyed tables. [ADR-0006] ⟸ needs 0.3.
- **1.4 ∥ Other phone-home** — remove autoupdate, experiments, `remote_server`, RTC, session-sharing. [ADR-0002]

**Gate (P0):** terminal builds & runs **fully offline**, AI temporarily disabled, audit test **green** (zero egress).
> The `graphql`/`ServerApiProvider` core can't be fully removed yet — the AI path still references it. Finished in 2.4.

---

## Wave 2 — Native BYOK AI + secrets (P1)
*Critical path. Note: parts of Wave 3 can start here — see Parallelization.*

- **2.1 `LocalAIClient` + `LocalMultiAgentBackend`** — pull Warp's server-side request translation client-side; inject at `lib.rs:1162`. [ADR-0003] ⟸ needs 1.2.
- **2.2 ∥ Provider adapters** — OpenAI, Anthropic, Google, and a generic OpenAI-compatible/local (Ollama) endpoint (providers parallelize among themselves). [ADR-0003, 0008] ⟸ needs 2.1.
- **2.3 Streaming + client-side tool-call loop.** [ADR-0003] ⟸ needs 2.1.
- **2.4 Finish the network gut** — retire `ServerApiProvider`; remove `graphql`/`warp_graphql_schema`/`http_server`/`websocket`. [ADR-0002] ⟸ needs 2.1–2.3 (AI off the backend). *Updates the audit allowlist to permit the one user-configured provider host.*
- **2.5 ∥ Secrets vault** — de-couple `managed_secrets` from GCP; local encrypted store for API keys. [PRD §6.6] — needed before AI is usable.

**Gate (P1):** native agent talks **directly** to your provider with your key; secrets local; **zero egress except the provider you configured.**

---

## Wave 3 — MCP + multi-agent hosting + agent-assets (P2)
*Parallel tracks with internal deps. **Prerequisite:** close the three parked grills first — [0009](adr/README.md) (CLI integration depth), 0010 (agent-assets semantics), 0011 (MCP host: elicitation/roots).*

- **3.1 ∥ CLI-agent hosting** — host Claude Code/Codex/pi via rich surfaces (Claude Agent SDK, Codex exec, pi RPC/SDK); un-hook Claude/Codex/Gemini from Warp's backend; **pi is net-new**. [ADR-0008, 0009] — *can start during Wave 2 (needs no native AI).*
- **3.2 ∥ Agent-assets + skill manager** — native load of `~/.claude`, `~/.codex`, `~/.agents` assets; agentfiles-style manager. [ADR-0010] — *largely independent; can start during Wave 2.*
- **3.3 MCP config propagation** — Drive as bidirectional config authority; import-then-own; per-client config adapters. [ADR-0013] ⟸ needs 3.1 (clients to propagate to).
- **3.4 MCP host capabilities** — prompts, roots, elicitation, subscriptions; **sampling** ⟸ needs Wave 2 (serves your BYOK LLM to servers). [ADR-0011]

**Gate (P2):** configure an MCP server once → every client has it; the native agent fully uses modern MCP servers; CLI agents are first-class.

---

## Wave 4 — Budgets & metering (1.0)

- **4.1 Budget primitive** — per-run budgets + per-server consent + active opt-in on exhaustion; native agent & sampling metered at Drive's own LLM call. [ADR-0014] ⟸ needs 2.1.
- **4.2 Subagent budget enforcement** — unified local metering proxy (validated: no native per-run controls to delegate to). [ADR-0014] ⟸ needs 3.1.
- **4.3 ∥ MCP-protocol-currency automation** — Claude GH Action to track the spec. [PRD backlog] — independent/continuous.

---

## Wave 5 — Full local parity (P3) — *definition of done*
*Mostly verify-and-fix on already-kept local crates; embarrassingly parallel per feature once the post-strip core is stable.*

- **5.x ∥** blocks/commands · completions · workflows · notebooks · themes · vim mode · … — verify each works offline; re-home any cloud-coupled feature locally. [ADR-0012]

**Gate:** full local Warp parity (cloud features excluded by design) = **roadmap complete.**

---

## Key dependency edges

| Edge | Why |
|------|-----|
| everything ⟸ **0.1** | nothing builds until the fork compiles |
| **1.3** ⟸ 0.3 | don't cut sync until its read-paths are mapped |
| **2.1** ⟸ 1.2 | native AI needs the account-gate gone |
| **2.4** ⟸ 2.1–2.3 | can't gut the network until AI is off the backend |
| **3.3** ⟸ 3.1 | propagation needs hosted clients to propagate to |
| **3.4 sampling** ⟸ Wave 2 | sampling serves the native BYOK LLM |
| **4.1** ⟸ 2.1 · **4.2** ⟸ 3.1 | budgets meter the LLM call / the hosted agents |

## Parallelization callouts

- **Wave 1** — all four strip tracks run concurrently.
- **Wave 2** — provider adapters (2.2) and secrets (2.5) run alongside the 2.1→2.3 spine.
- **Wave 2 ∥ Wave 3** — CLI hosting (3.1) and agent-assets (3.2) need *no* native AI; start them **during** Wave 2 to shorten the path to P2.
- **Wave 5** — parity work is per-feature independent; fan out widely once the core is stable.
- The grills for 0009/0010/0011 can be run **any time before** their Wave-3 tracks — ideally during Wave 1–2 so Wave 3 starts unblocked.
