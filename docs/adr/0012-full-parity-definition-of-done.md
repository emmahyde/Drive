# ADR-0012: Fidelity — full local parity is the definition of done

- **Status:** Accepted
- **Date:** 2026-06-08
- **Deciders:** project author

## Context

Sequencing prioritizes AI and the named must-haves, but the top-level roadmap is **not** considered complete until Drive reaches full local-feature parity with Warp. We need to ship value early without redefining "done" down to an MVP.

## Technical context

From `architecture-map.md` §2, §9:

- The parity surface (blocks, completions, workflows, notebooks, themes, vim mode, etc.) is mostly local crates already in the "keep" set.
- Cloud-dependent features (Warp Drive sync, teams, session sharing, ambient cloud agents) are **excluded from parity by design** (ADR-0002, ADR-0004, ADR-0006).

## Decision drivers

- User mandate: "FULL PARITY must be achieved for the top-level roadmap to be COMPLETED."
- But: ship usable value at each phase, not only at the end.

## Considered options

1. **MVP-only** — contradicts the mandate.
2. **Full parity = done, delivered in phases** — early value + a clear finish line.
3. **Parity-first** — too slow to first value.

## Decision

Phased delivery, with **full local parity as the definition of done**:

- **P0** — strip → an offline, zero-egress terminal that builds & runs (macOS).
- **P1** — native BYOK AI (ADR-0003) + secrets vault.
- **P2** — first-class MCP (ADR-0011) + CLI-agent hosting (ADR-0009) + agent-asset/skill manager (ADR-0010).
- **P3** — full local parity: workflows, notebooks, themes, completions, etc.

Cloud-dependent features are explicitly out of parity scope.

## Consequences

- **Positive:** each phase is independently usable; the finish line is unambiguous.
- **Negative / cost:** a long tail of work to reach "done"; parity must be tracked against a moving upstream.
- **Neutral / follow-ups:** the exact parity checklist is enumerated in the PRD (§6) and SPEC as phases close.

## References

- `architecture-map.md` §2, §9.
- Related: ADR-0006 (persistence), ADR-0007 (platform), ADR-0009/0010/0011 (P2 features).
