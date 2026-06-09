# ADR-0009: Multi-agent CLI integration — harness chassis + richest structured surface per agent

- **Status:** Proposed (drafted solo 2026-06-09, awaiting grill/sign-off)
- **Date:** 2026-06-09
- **Deciders:** project author

## Context

ADR-0008 fixed the scope: Drive hosts Claude Code, Codex, and pi as first-class agents alongside the native BYOK agent. This ADR decides the *depth* — what surface Drive uses to drive each agent, and what "first-class, same-quality hosting" (PRD §3) concretely requires. The cmux-grade path (a pane that merely runs the CLI) is an explicit PRD non-goal, so the floor is high: hosted sessions must get native rendering and session management, not a dumb terminal.

## Technical context

From `architecture-map.md` §6, verified 2026-06-09:

- **A working chassis already exists.** `ThirdPartyHarness` (`app/src/ai/agent_sdk/driver/harness/`) drives Claude Code, Codex, and Gemini fully client-side: the harness launches the CLI in Drive's own PTY (`claude_code.rs:388,492`; `codex.rs:330`) and tracks runner state through the session lifecycle (`Preexec` → running, `claude_code.rs:218`).
- **Structure comes from native-transcript interop, not an RPC.** `claude_transcript.rs` reads/writes Claude's own `~/.claude` jsonl layout and `sessions-index.json` (`:10`, `:238`) so Drive can render the session and support `claude --resume` — the agent's on-disk format *is* the integration surface today.
- **Warp-server coupling to strip:** the harness uploads transcript envelopes to Warp's backend/GCS (`claude_transcript.rs:1-16` module header) and injects Warp's server URL. Both violate ADR-0002 and go.
- **`pi`/`omp` has no harness** — net-new work (map §6).
- Richer machine surfaces exist upstream of the PTY (Claude Code headless `stream-json` / Agent SDK; Codex `exec --json` / app-server; a pi RPC mode) — **unverified here**; per ADR-0014's lesson, each is verified at implementation time, not assumed in this record.

## Decision drivers

- "Same quality as native" parity bar (PRD must-have, §3) — reject cmux-grade (PRD §4).
- Inherit existing sessions/config with zero re-setup (PRD §3); `--resume` interop already works via transcript interop.
- Three fast-churning external CLIs: the integration must degrade gracefully when an agent's surface changes.
- Zero-egress: hosted agents talk to their own providers by user choice — outside Drive's guarantee (SPEC §8 trust boundary) but inside its budget ambitions (ADR-0014).

## Considered options

1. **PTY-only hosting** — run each CLI in a pane. Rejected: the cmux-grade non-goal.
2. **Harness chassis as-is (PTY + transcript interop), minus server coupling** — proven, but caps depth at what transcripts expose (no mid-turn structure, no tool-call interception).
3. **Structured surfaces only** — drive every agent headless through its richest machine interface, render in Drive's native agent UI. Deepest, but discards working code and breaks when a surface churns.
4. **Hybrid: chassis + per-agent escalation** — keep (2) as the universal foundation and fallback; escalate each agent to its richest *stable* structured surface where one is verified.

## Decision

**We will adopt (4), the hybrid.** The harness chassis (PTY launch + native-transcript interop + resume) is the baseline every hosted agent gets, with the Warp-server coupling stripped — transcript envelopes persist to the local store (ADR-0006) instead of GCS. Per agent, Drive escalates to the richest structured surface that is verified stable at implementation time (candidates: Claude Agent SDK / `stream-json`, Codex `exec --json` / app-server, pi RPC); the chassis remains the fallback when a surface breaks. The **parity bar** defining "first-class": native task/block rendering, session resume, MCP + asset propagation (ADR-0013 / ADR-0010), and budget accounting hooks (ADR-0014). `pi` gets a net-new harness on the same chassis.

## Consequences

- **Positive:** reuses proven harness code; depth where it's cheap, resilience where surfaces churn; parity bar is testable per agent.
- **Negative / cost:** three external protocols to track; pi harness is net-new; per-agent escalation means uneven depth across agents at any given time.
- **Neutral / follow-ups:** transcript persistence moves into the local store (SPEC §5.8); the per-agent surface verification (which RPC/SDK/exec mode, which version) is implementation work recorded in SPEC §5.3, not re-decided here.

## References

- `architecture-map.md` §6.
- Source: `app/src/ai/agent_sdk/driver/harness/` (`claude_code.rs:218,388,492`; `codex.rs:330`; `claude_transcript.rs:10,238`).
- Related: ADR-0008 (scope), ADR-0013 (MCP config propagation), ADR-0010 (assets), ADR-0014 (budgets), ADR-0002 (trust boundary).
