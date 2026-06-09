# ADR-0007: macOS/Metal first; full cross-platform is roadmap

- **Status:** Accepted
- **Date:** 2026-06-08
- **Deciders:** project author

## Context

Warp is cross-platform, but its platforms are not equally complete. We need to pick a first target that maximizes fidelity and iteration speed.

## Technical context

From `architecture-map.md` §10 (core map):

- macOS uses a native **Metal** renderer (`crates/warpui/src/platform/mac/rendering/`) and is the most complete path: `NSApplication`, CoreText, dock/menu integration, code-signing.
- Linux/Windows/wasm use **wgpu** (WGSL); Windows compiles shaders via DXC; wasm is experimental.
- Build flow: `./script/bootstrap` → `./script/run`; OSS binary is `warp-oss`.

## Decision drivers

- Fastest path to a working tool; the author is on macOS.
- Highest-fidelity renderer first; learning velocity.

## Considered options

1. **macOS/Metal first, Linux fast-follow.**
2. **All-desktop from day one** — slower; triples the platform surface up front.
3. **Linux-first** — less complete than macOS in Warp today.

## Decision

We will target **macOS / Metal first**, keep the wgpu paths compiling but unprioritized, and treat full cross-platform support as a **roadmap goal, not a v1 gate**.

## Consequences

- **Positive:** fast, high-fidelity start on the most complete platform.
- **Negative / cost:** some macOS-specific code paths land first; cross-platform debt is deferred.
- **Neutral / follow-ups:** Linux (wgpu/Nix) is the natural second target.

## References

- `architecture-map.md` §10.
- Source: `crates/warpui/src/platform/mac/`; `script/run`.
- Related: ADR-0012 (parity / definition of done).
