# ADR-0008: AI scope — native BYOK agent + CLI-agent hosting + generic endpoint

- **Status:** Accepted
- **Date:** 2026-06-08
- **Deciders:** project author

## Context

The product needs more than a thin multiplexer for external agents (the cmux-grade path was explicitly rejected). It must deliver Warp's native terminal⇄AI depth **and** host best-in-class CLI agents **and** allow arbitrary providers including local.

## Technical context

From `architecture-map.md` §6 (AI map):

- Native agent path = ADR-0003 (`LocalAIClient` + `LocalMultiAgentBackend`).
- BYO-CLI harnesses already work fully client-side: `ThirdPartyHarness` (`app/src/ai/agent_sdk/driver/harness/`) covers **Claude Code, Codex, Gemini** — they launch as subprocesses talking directly to providers via env creds; Warp only injects its server URL + uploads transcripts. `OpenCode` = Unsupported; **`pi`/`omp` is net-new**.
- Generic/local provider already modeled by `CustomEndpoint` (`crates/ai/src/api_keys.rs:36`).

## Decision drivers

- Native, terminal-aware AI is the differentiator (must-have #1).
- First-class Claude Code / Codex / pi integration (must-have #5).
- Provider freedom incl. local models; privacy.

## Considered options

- **A. Native agent only.**
- **B. CLI-host only** — rejected (cmux-grade; loses native depth).
- **C. All three.**

## Decision

Scope is **all three**: (1) a native BYOK agent (ADR-0003); (2) first-class hosting of **Claude Code, Codex, and pi** (Gemini comes along for free); (3) a generic OpenAI-compatible / local endpoint. `pi`/`omp` is net-new harness work; the *depth* and parity bar of CLI hosting is decided separately in ADR-0009 (grill).

## Consequences

- **Positive:** satisfies every stated AI must-have; users pick native or their preferred CLI agent.
- **Negative / cost:** three AI surfaces to maintain; the `pi` harness is net-new.
- **Neutral / follow-ups:** the Claude/Codex/Gemini harnesses mostly need un-hooking from Warp's backend rather than building.

## References

- `architecture-map.md` §6.
- Source: `app/src/ai/agent_sdk/driver/harness/`; `crates/ai/src/api_keys.rs:36`.
- Related: ADR-0003 (transport), ADR-0009 (CLI integration depth), ADR-0011 (MCP).
