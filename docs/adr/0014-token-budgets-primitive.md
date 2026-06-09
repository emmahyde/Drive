# ADR-0014: Token budgets as a first-class primitive

- **Status:** Accepted (policy) — enforcement mechanism deferred to 1.0
- **Date:** 2026-06-08
- **Deciders:** project author

## Context

Drive has multiple token-spenders: the native BYOK agent, MCP server *sampling* (ADR-0011), and hosted CLI subagents (ADR-0008/0009). The user wants uniform cost + risk control over all of them — bounding a runaway or compromised spender — with **subagents as the priority case**. The need surfaced while designing MCP sampling consent; the answer generalizes beyond sampling.

## Technical context

- Native agent + MCP sampling are metered **precisely**, because Drive makes the LLM call itself (ADR-0003, `LocalMultiAgentBackend`).
- Hosted CLI subagents call their providers **directly** (`architecture-map.md` §6), so Drive doesn't see their spend without extra mechanism.
- Existing local usage tracking — `AIRequestUsageModel` (`app/src/lib.rs:1321`, `request_usage_model.rs`) — is a foundation to build on.
- **Validated (web research, 2026-06-08):** native agent budget controls are **account/monthly-level, not per-run** — Claude Code's `/usage-credits` monthly cap (prompts to raise on hit) and Console workspace spend limits; Codex exposes only plan-level limits + a non-user-facing internal goal `token_budget`; pi shows none. The widely-cited `--token-budget` CLI flag is blog lore, absent from Anthropic's docs. So **delegation to native per-run budgets is *not* available** — per-run enforcement (this ADR's policy) needs the proxy or after-the-fact usage-parsing. (Agent SDK per-run budget: unconfirmed — corpus gap.)

## Decision drivers

- Uniform cost/risk control across every spender; bound runaway or compromised ones.
- Matches the project's cost-and-control ethos.
- Subagents are the priority consumer.

## Considered options

1. **Sampling-only budget** — solves the immediate MCP case, ignores the rest.
2. **General per-source primitive** — every token-spender carries a budget.

## Decision

**Budgets are a first-class Drive primitive across every token-spender.** Policy:

- Budget is set **per run**.
- **Per-server consent** gates whether an MCP server may sample at all.
- On exhaustion, Drive **actively prompts and requires explicit opt-in** to continue — hard stop by default; no silent pass, no auto-extend.
- Denominated in **tokens**, with the **$ equivalent shown**.

**Enforcement mechanism is deferred (1.0 workstream), not designed now.** The native agent and sampling enforce at Drive's own LLM call; **subagent enforcement should delegate to each agent's native budget controls where available** (verify first), with a unified local proxy or best-effort usage-parsing as fallbacks.

## Consequences

- **Positive:** uniform, predictable cost/risk control; subagents bounded; aligns with the control ethos.
- **Negative / cost:** subagent enforcement is unresolved and depends on native controls (or a fallback); a cross-spender metering UI must be built.
- **Neutral / follow-ups:** builds on `AIRequestUsageModel`; **verify native agent budget controls before designing custom machinery** (the lesson that produced this deferral).

## References

- `architecture-map.md` §6 (`AIRequestUsageModel`; CLI subagents call providers directly).
- Related: ADR-0003 (metering point), ADR-0008/0009 (subagents), ADR-0011 (sampling consumer), ADR-0002 (a proxy fallback would unify with the egress allowlist).
- **Validated (2026-06-08):** web-research corpus at `~/work/codemode-mcp/.claude/research/agent-budget-controls-20260608/` — Claude Code costs doc, Codex pricing/limits, Codex issue #24629, pi npm. Finding: native controls are account/monthly-level; per-run enforcement requires a metering layer. Still open for 1.0: confirm the Agent SDK's per-run options.
