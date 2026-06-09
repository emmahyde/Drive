# ADR-0013: MCP server configuration — Drive as the bidirectional config authority

- **Status:** Accepted
- **Date:** 2026-06-08
- **Deciders:** project author

## Context

MCP is a first-class concept in Drive (ADR-0011). A user shouldn't configure the same MCP server separately in Drive's native agent, Claude Code, Codex, and pi — they should configure it once and have every client get it. Users also arrive with MCP servers already configured in those CLI agents (the "inherit existing config" must-have, #6). So the question is how Drive's MCP registry relates to each hosted client's own config.

## Technical context

From `architecture-map.md` §6:

- The CLI harnesses already write each agent's config on launch — e.g. `~/.claude/settings.json`, `.mcp.json` (`app/src/ai/agent_sdk/driver/harness/`). The fan-out mechanism exists.
- Drive already watches `~/.warp/mcp.json` + `.warp/mcp.json` via `app/src/ai/mcp/file_based_manager.rs` — a user-level + project-level registry pattern is in place.
- MCP client transports are stdio / streamable-HTTP / SSE (`crates/mcp/src/runtime.rs`); server entries are portable across clients.

## Decision drivers

- Configure once, propagate everywhere (Drive's native agent + all hosted CLI agents).
- Inherit existing config without surprising the user (#6) — never silently wipe servers they already set up.
- Keep a single, predictable source of truth.

## Considered options

1. **One-way** — Drive's registry is sole authority; rewrites each client's config on launch. Predictable, but clobbers servers added directly in a client.
2. **Bidirectional / import-then-own** — on first run, discover + import each client's existing servers, merge into Drive's registry, then propagate.
3. **Read-only aggregation** — Drive reads every client's config but never writes; no single authority, no propagation.

## Decision

**We will adopt (2), bidirectional / import-then-own.** On first run Drive discovers and imports each hosted client's existing MCP servers into its registry; thereafter Drive is the propagating authority, writing its merged registry into each client's native config (at launch, and live where feasible). **Merge rule:** Drive's registry wins on conflict, but a discovered server is **never silently dropped** — it's surfaced for review. The registry has user-level and project-level scopes, mirroring the existing `~/.warp/` + `.warp/` split (renamed to Drive's paths).

## Consequences

- **Positive:** one place to manage MCP; every client stays in sync; honors inherit-existing-config; no surprise wipes.
- **Negative / cost:** requires a per-client config adapter (Claude Code / Codex / pi formats) and a merge/conflict surface; two-way edge cases (a server added directly in a client *after* import) need a re-sync/reconcile path.
- **Neutral / follow-ups:** the per-client adapters are the concrete spec work (SPEC §5.4); MCP endpoints remain user-configured and therefore allowlisted-by-design under ADR-0002.

## References

- `architecture-map.md` §6.
- Source: `app/src/ai/mcp/file_based_manager.rs`; `app/src/ai/agent_sdk/driver/harness/`; `crates/mcp/src/runtime.rs`.
- Related: ADR-0011 (MCP host capabilities), ADR-0009 (multi-agent integration), ADR-0002 (egress invariant), and PRD §6.7 (config inheritance).
