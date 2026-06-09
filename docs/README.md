# Drive

*A local-first, privacy-respecting agentic terminal — a fork-and-strip of Warp with every phone-home removed except the LLM and MCP endpoints you choose.*

## What this is

Drive is a derivative of the open-source Warp client (`warpdotdev/warp`, AGPL-3.0) reduced to a **local-first, zero-egress-by-default** agentic terminal. We keep Warp's terminal⇄AI depth and rebuild its AI to call providers directly with your own keys. We remove analytics, sign-in, cloud sync, crash reporting, autoupdate, and every other network surface. The *only* outbound traffic Drive itself makes is to LLM providers and MCP servers **you** configure.

> **Naming:** Warp's cloud-sync feature is *also* called "Drive." In these docs, **"Warp Drive"** = Warp's sync subsystem (removed); **"Drive"** = this project.

## Locked decisions
*The frame we're building to. See `adr/` for the reasoned records.*

- **Motivation** — privacy + learning. "There's no reason something like this couldn't exist"; multiplexer-style tools (cmux, …) don't deliver Warp's native depth.
- **Posture** — **fork-and-strip**, stays **AGPL-3.0**, source published. *Not* clean-room. (Clean-room reconsidered only if a closed-source product is ever wanted — out of current scope.) → [ADR-0001](adr/0001-licensing-posture.md)
- **Privacy invariant** — Drive never transmits anything to *us, the distributor*, or any party you didn't configure. Every external connection is opt-in and user-set. A spawned third-party agent talking to its own provider is *your* choice — allowed, but outside Drive's egress control. Enforced, not merely deleted: egress allowlist + build-time exclusion of network crates + an audit test. → ADR-0002
- **AI** — all three: (1) a rebuilt **native BYOK agent** calling OpenAI/Anthropic/Google directly; (2) **first-class hosting** of external CLI agents (Claude Code, Codex, pi/oh-my-pi) via their richest surfaces; (3) a **generic custom endpoint** (OpenAI-compatible / local Ollama / anything). → ADR-0003, ADR-0008
- **Platform** — **macOS / Metal first**, Linux (wgpu) fast-follow. Full cross-platform is roadmap, not v1. → ADR-0007
- **Fidelity** — sequencing prioritizes AI + the must-haves, but **full local parity (workflows, notebooks, themes, completions) is the definition of done** for the top-level roadmap. → ADR-0012

## Must-haves
1. The terminal and its live, native AI integration.
2. Block/panel interaction commands.
3. QOL for switching in and out of an agent chat.
4. First-class control over secrets.
5. Same-quality integration with Claude Code, Codex, and pi.
6. Inherit & seamlessly reuse existing config + authorizations (shell, CLI-agent creds, MCP configs).
7. MCP as a first-class concept covering the entire current protocol — even capabilities provider APIs don't expose yet.

## Documents
- [PRD.md](PRD.md) — product requirements (what / why / for whom).
- [adr/](adr/) — architecture decision records (each load-bearing decision).
- [SPEC.md](SPEC.md) — technical specification (how).
- [ROADMAP.md](ROADMAP.md) — high-level implementation ordering: dependency waves + parallel tracks.
- [architecture-map.md](architecture-map.md) — evidence base: how Warp is built and where the seams are (from the source maps; cloud-sync map still pending — see [ADR-0006](adr/0006-local-persistence.md)).

## Methodology note

This repo also documents the **method**: how to take an AGPL, SaaS-coupled application and reduce it to a local-first, zero-egress tool by cutting at well-defined seams. This is a *fork-and-strip* methodology, **not** a legal clean-room — we read the original source, which a defensible clean-room forbids (see [ADR-0001](adr/0001-licensing-posture.md)).
