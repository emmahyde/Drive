# Drive Implementation Plans
*Written 2026-06-09 at `drive/wave2` (`d1aec00`). Audience: the next implementing agent, on a machine with full Xcode.*

These plans cover **all remaining work to reach full local parity** (the ADR-0012 definition of done). They are the execution layer under the existing doc spine: [ROADMAP.md](../ROADMAP.md) holds the ordering, [SPEC.md](../SPEC.md) the how, [the ADRs](../adr/README.md) the decisions (all 15 Accepted), and [architecture-map.md](../architecture-map.md) the cited evidence base.

## Index

| Plan | Roadmap tracks | Depends on |
|------|----------------|------------|
| [wave-2-completion.md](wave-2-completion.md) | verification debt + 2.4 network gut | nothing — **start here** |
| [wave-3-cli-agent-hosting.md](wave-3-cli-agent-hosting.md) | 3.1 | a green full build |
| [wave-3-agent-assets.md](wave-3-agent-assets.md) | 3.2 | a green full build |
| [wave-3-mcp.md](wave-3-mcp.md) | 3.3 + 3.4 | import side: nothing; propagation: 3.1; sampling: Wave 2 done |
| [wave-4-budgets.md](wave-4-budgets.md) | 4.1, 4.2, 4.3 | 4.1 ⟸ Wave 2; 4.2 ⟸ 3.1 |
| [wave-5-parity.md](wave-5-parity.md) | 5.x | post-strip core stable (after wave-2-completion) |

## State of the world

**Done and merged on `drive/wave2`:**

- Wave 0 (fork/rebrand, egress guardrail, sync map) and Wave 1 (telemetry, auth→local-user, sync transport cut, phone-home strip).
- Wave 2 tracks 2.1 + 2.3 (`LocalAIClient`, `LocalMultiAgentBackend`, streaming + tool loop), 2.2 (OpenAI/Anthropic/Google/OpenAI-compat provider adapters), 2.5 (secrets via OS keychain; `managed_secrets` GCP path scrubbed).
- Verification evidence: [the Waves 1–2 completion report](../reports/wave-1-2-completion.md).

**Not done:**

- Track 2.4 (network gut): `graphql`, `warp_graphql_schema`, `http_server`, `websocket`, `firebase`, `warp_server_auth`, `cloud_object_client`, `remote_server` still exist and are still wired into `app/Cargo.toml`; `ServerApiProvider` is still constructed in `app/src/lib.rs`. Waves 1–2 neutralized *behavior*, not wiring.
- All of Waves 3, 4, 5.

## The one thing to know about prior verification

Waves 1–2 were built on a machine **without** the Metal shader compiler: nothing that links `warpui` was ever compiled. All verification was per-crate (`cargo check -p ai`, `cargo test -p ai --no-run`, `cargo test -p http_client --test zero_egress`). Therefore:

1. **Your first task is a full `cargo build`** — expect compile breakage in `app/` from edits that were never buildable, and fix forward. [wave-2-completion.md](wave-2-completion.md) sequences this before anything else.
2. **Nothing GUI-dependent has ever been run.** The offline smoke test and the native-AI end-to-end smoke are still owed.

## Standing gates
*These hold for every plan, every commit.*

- **Zero-egress audit:** `cargo test -p http_client --test zero_egress` stays green (ADR-0002). Anything touching the network updates the audit's assertions, never weakens them.
- **Full build green** once wave-2-completion establishes it.
- **Doc sync:** work lands with its docs — SPEC section updated to what was built, map anchors re-verified, new decisions get ADRs, [WORKLOG](../../.claude/WORKLOG.md) entry per task. The completion ritual in each plan's done criteria is part of the work.

## Conventions the plans share

- Task IDs are per-plan (each plan has its own `## Index` table); sizes are S/M/L.
- Every `file.rs:line` anchor was verified against source on 2026-06-09 — re-verify on edit, the tree will drift as you land work.
- External-tool behavior (CLI agent flags, on-disk formats of `~/.claude` / `~/.codex` assets, provider usage fields) is marked **verify-at-implementation** wherever it wasn't verified locally; do not build on those claims without checking the installed version first.
- Cross-plan coordination points are called out inline (MCP prompts share the palette surface with assets; sampling's budget gate bridges to Wave 4; CLI parity bar includes budget hooks).

