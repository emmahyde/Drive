# ADR-0011: MCP host — full current-protocol client coverage, phased, consent-gated sampling

- **Status:** Proposed (drafted solo 2026-06-09, awaiting grill/sign-off)
- **Date:** 2026-06-09
- **Deciders:** project author

## Context

PRD §3 makes MCP a first-class concept with *full current-protocol coverage*. Warp's client implements only a slice of the protocol, so the grill question was scope: which client capabilities to add, in what order, and what "full coverage" means against a moving spec (the PRD backlog already plans a spec-tracking automation).

## Technical context

Verified 2026-06-09:

- **Warp's MCP client is built on rmcp** (the official Rust MCP SDK) with `client`, `client-side-sse`, `auth`, `transport-streamable-http-client-reqwest`, `transport-child-process` features (`crates/mcp/Cargo.toml:20,35`). Transports (stdio / streamable-HTTP / SSE) and OAuth are already covered.
- **Only `tools` + `resources` are wired:** after connect, the runtime queries exactly `query_resources_for` / `query_tools_for` (`crates/mcp/src/runtime.rs:320-321`). Prompts, sampling, elicitation, roots, and resource subscriptions are absent (map §6).
- Because rmcp carries the protocol surface, the gap is **wiring + UI**, not protocol plumbing.
- The sampling consumer exists: `LocalMultiAgentBackend` makes Drive's own LLM calls (ADR-0003), so sampling is metered precisely (ADR-0014 technical context).
- MCP endpoints are user-configured and therefore allowlisted-by-design under the egress invariant (ADR-0002, SPEC §5.1); config authority is decided (ADR-0013).

## Decision drivers

- "Full current-protocol coverage" is a stated must-have — partial coverage fails the PRD.
- Sampling without cost/consent control is a runaway-spend and prompt-injection risk (the concern that produced ADR-0014).
- Elicitation requires a new native UI surface; prompts/roots/subscriptions are cheap given rmcp.
- The spec moves; "full" must be pinned to a revision, not chased open-endedly.

## Considered options

1. **Status quo (tools + resources)** — fails the must-have.
2. **Everything at once** — sampling and elicitation land ungated alongside the cheap wins; cost/risk surface opens before its controls exist.
3. **Phased full coverage, consent-gated sampling** — wire the low-risk capabilities first; gate the two that need new UX behind their controls.

## Decision

**We will adopt (3).** Full client coverage of the MCP spec revision current at Wave 3 implementation time, in two tiers:

- **Tier 1 (cheap wins, Wave 3 start):** `prompts` (surfaced as invocable palette entries — the same surface ADR-0010 gives skills), `roots` (populated from Drive's project/workspace context), `resources/subscribe` (rmcp subscription → invalidate and refresh the context the native agent assembles).
- **Tier 2 (needs new UX, lands with its controls):** `elicitation` (a native modal/inline form surface), then `sampling` — routed through `LocalMultiAgentBackend`, **off by default**, gated by per-server consent and a per-run token budget (ADR-0014 policy). No server samples silently.

"Full coverage" is pinned to the spec revision implemented; the PRD backlog's spec-tracking automation owns drift after that. Server-side MCP (Drive *as* an MCP server) stays out of scope.

## Consequences

- **Positive:** the must-have is satisfied with a defensible order; Tier 1 is mostly rmcp wiring; sampling arrives with its consent + budget controls instead of before them.
- **Negative / cost:** elicitation UI is a genuinely new surface; sampling consent/budget UX must be designed (ADR-0014's deferred mechanism becomes load-bearing here); subscriptions add cache-invalidation paths to context assembly.
- **Neutral / follow-ups:** capability-by-capability wiring detail belongs in SPEC §5.4; the spec-tracker backlog item (PRD §8) keeps "full" honest over time.

## References

- Source: `crates/mcp/Cargo.toml:20,35`; `crates/mcp/src/runtime.rs:320-321`.
- `architecture-map.md` §6.
- External: MCP specification (capability set: tools, resources, prompts, sampling, roots, elicitation, subscriptions); rmcp (official Rust SDK).
- Related: ADR-0002 (allowlisted-by-design), ADR-0003 (sampling consumer), ADR-0013 (config authority), ADR-0014 (budgets + consent), ADR-0010 (prompt surfacing).
