# Drive — Product Requirements Document

*Status: DRAFT v0 · Audience: author (single-user) + methodology record · Last updated: 2026-06-08*

## 1. Summary

Drive is a local-first, privacy-respecting agentic terminal: a fork of the open-source Warp client with all analytics, sign-in, cloud sync, crash reporting, autoupdate, and non-essential network removed. It preserves Warp's native terminal⇄AI integration (rebuilt to call LLM providers directly with your own keys), first-class-hosts external CLI agents (Claude Code, Codex, pi), treats MCP as a first-class protocol, and makes agent assets (skills/commands/agents) first-class objects. The only network egress Drive itself makes is to user-configured LLM and MCP endpoints.

## 2. Problem & context

*[DRAFT]* Warp delivers best-in-class terminal⇄AI integration but couples it to a mandatory account, a cloud backend that proxies all AI, plus analytics and sync. Privacy-conscious / local-first users can't get Warp's depth without that coupling. Multiplexer-style alternatives (cmux, …) host external agents but lack Warp's native depth. The client is now open source (AGPL-3.0), so a local-first version *can* exist.

> Refine: name precisely what falls short in cmux et al. (short brainstorm when we draft this).

## 3. Goals

*[DRAFT]*
- Preserve Warp's native terminal⇄AI experience, running fully local with BYO keys.
- Guarantee zero egress except to user-configured LLM/MCP endpoints — enforced and testable.
- First-class, same-quality hosting of Claude Code, Codex, and pi/omp.
- MCP as a first-class concept with full current-protocol coverage.
- Agent assets (skills/commands/agents/prompts) loaded natively and managed in-app.
- Inherit existing shell, agent, and MCP config/auth with zero re-setup.
- macOS/Metal first; reach full Warp local-feature parity as the definition of done.

## 4. Non-goals

*[DRAFT]*
- No clean-room reimplementation; no relicensing (stays AGPL-3.0).
- No account, cloud sync, team features, or telemetry — ever, by design.
- No closed-source / commercial distribution (current scope).
- Not a thin agent multiplexer (the cmux-grade path is explicitly rejected).

## 5. Target user & use-cases

*[To be written]* Primary: the author (privacy-conscious power user). Use-cases: daily-driver terminal; in-terminal native AI; running CLI agents with native UX; managing skills/MCP.
> Audience is "just me for now" + a methodology record — confirm whether to write personas at all or keep it single-user.

## 6. Functional requirements
*[To be written — grouped]*

- **6.1 Terminal core** — blocks, PTY, shell integration, GPU rendering.
- **6.2 Native AI integration (BYOK direct-to-provider)** — ⚠️ **GRILL**: depends on the AI-transport re-architecture (ADR-0003); needs the AI map.
- **6.3 CLI-agent hosting (Claude Code / Codex / pi)** — ⚠️ **GRILL**: integration depth & the "same quality" parity bar (ADR-0009).
- **6.4 MCP (first-class, full protocol)** — ⚠️ **GRILL**: scope vs Warp's `mcp` crate; which capabilities (sampling / elicitation / roots / resource subscriptions) (ADR-0011).
- **6.5 Agent assets + skill manager** — ⚠️ **GRILL**: what "loaded into the environment" concretely enables (ADR-0010).
- **6.6 Secrets** — first-class local secrets/vault; de-couple `managed_secrets` from GCP.
- **6.7 Config & auth inheritance** — shell dotfiles/env, CLI-agent creds, MCP configs.

## 7. Non-functional requirements

*[To be written]* Privacy invariant (ADR-0002), render/perf parity with Warp (Metal), fully-offline operation, secret security, AGPL compliance.

## 8. Scope & roadmap (phased)

*[DRAFT]*
- **P0** — strip → offline, zero-egress terminal that builds & runs on macOS.
- **P1** — native BYOK AI + secrets vault.
- **P2** — first-class MCP + CLI-agent hosting + agent-asset/skill manager.
- **P3** — full local parity (workflows, notebooks, themes, completions). ← **definition of done.**
- **Backlog (continuous, unscheduled)** — track the MCP spec and auto-alert / open a PR against Drive when the protocol ships new capabilities (candidate mechanism: a Claude GitHub Action), keeping the MCP host current. *(Noted for later; not yet designed.)*

## 9. Assumptions
*[To be written]*

## 10. Dependencies & constraints
*[To be written]* Rust 1.92; macOS/Metal toolchain; AGPL obligations; upstream Warp churn.

## 11. Risks
*[To be written]* Upstream re-strip burden; AI-transport rebuild complexity; MCP full-spec scope; full-parity is a large surface.

## 12. Open questions
*[To be written]* (collects grill outcomes.)
