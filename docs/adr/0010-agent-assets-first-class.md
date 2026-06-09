# ADR-0010: Agent assets — discover in place, load natively, manage in-app

- **Status:** Proposed (drafted solo 2026-06-09, awaiting grill/sign-off)
- **Date:** 2026-06-09
- **Deciders:** project author

## Context

PRD §6.5: agent assets (skills / commands / agents / prompts / rules) are first-class objects, "loaded natively and managed in-app." The grill question was what *loaded into the environment* concretely enables. Users arrive with assets already on disk under `~/.claude`, `~/.codex`, `~/.agents`, and project-level `.claude/` — and the inherit-with-zero-re-setup must-have (PRD §3) applies to assets exactly as it does to MCP config (ADR-0013).

## Technical context

Verified 2026-06-09:

- **Warp already ships a skill subsystem.** `app/src/ai/skills/` contains a `SkillManager` (`skill_manager.rs:54`), global-skill resolution (`global_skills.rs`, `resolve_skill_spec.rs`), and file watchers. It discovers `SKILL.md` files in both `.claude/skills/` and `.agents/skills/` layouts, local and remote (`global_skills_tests.rs:44,86-110`); Warp-managed skills live in a watched Warp-home dir (`warp_managed_paths_watcher.rs:72`).
- **Rules already load from standard paths:** project rules from `AGENTS.md`/`CLAUDE.md` (`metadata_project_rules.rs`), global rules from `~/.agents/AGENTS.md` (`facts/view/rule.rs:53`).
- **Agent profiles exist** (`agent_sdk/agent_config.rs`), with `cloud_agent_config` as a cloud-object family in the local store (map §9). The cloud-backed asset APIs (`list_skills`, agent CRUD on `AIClient`) are stubbed `Err` in local mode (SPEC §5.2).
- The local store (`CloudModel` + dedicated tables, ADR-0006) is the in-app persistence layer assets can use.

## Decision drivers

- Zero re-setup: existing `~/.claude` / `~/.agents` / `~/.codex` assets must just work (PRD §3).
- Don't fork the user's files: the CLI agents keep reading their own dirs, so any copy Drive owns will drift.
- Native depth: assets must reach the native agent's context, not just be listed.
- One pane of glass: a single manager UI across all sources.

## Considered options

1. **Drive-native asset format + migration** — forces conversion, breaks inheritance, drifts from the CLI agents' live dirs.
2. **Import-then-own into Drive's store** (ADR-0013's pattern) — right for *config*, wrong for assets: asset files are the CLI agents' runtime data, and a Drive-owned copy diverges the moment the user edits either side.
3. **Discover in place + load natively + manage in-app** — Drive reads assets where they live and edits them there; no second copy exists.

## Decision

**We will adopt (3)**, a three-layer model:

1. **Discover in place.** Extend the existing discovery (skills subsystem + rules paths) to a unified, file-watched asset registry over `~/.claude`, `~/.agents`, `~/.codex`, and project-level equivalents. Drive never copies or takes ownership of these files; editing them in place *is* the propagation (the inverse of ADR-0013, deliberately).
2. **Load natively.** "Loaded into the environment" means: skills and rules are injected into the native agent's context assembly (map §6); skills/prompts/commands surface as invocable palette entries; agent definitions surface as selectable profiles for the native agent.
3. **Manage in-app.** One asset-manager UI lists every discovered asset with source provenance and supports create/edit/delete. Assets *created* in Drive are written to the user-level standard dirs (default `~/.agents`) so hosted CLI agents inherit them too — configure-once, generalized from ADR-0013.

Cloud-backed asset APIs stay stubbed; the registry is wholly local.

## Consequences

- **Positive:** zero re-setup; no drift (single source of truth is the user's own files); native-agent parity with what the CLI agents see; one manager.
- **Negative / cost:** per-format adapters (SKILL.md, Claude command/agent frontmatter, Codex prompts) and watcher fan-out across several roots; in-place editing means Drive must respect each format's quirks rather than normalizing.
- **Neutral / follow-ups:** which directory layouts/formats are in v1 scope is SPEC §5.5 work; Drive-native assets in the local store remain available for assets with no on-disk standard (e.g. notebook-embedded prompts).

## References

- Source: `app/src/ai/skills/` (`skill_manager.rs:54`, `global_skills_tests.rs:44,86-110`), `app/src/warp_managed_paths_watcher.rs:72`, `app/src/ai/metadata_project_rules.rs`, `app/src/ai/facts/view/rule.rs:53`, `app/src/ai/agent_sdk/agent_config.rs`.
- `architecture-map.md` §6, §9.
- Related: ADR-0013 (the import-then-own contrast), ADR-0009 (hosted agents consume the same assets), ADR-0006 (local store).
