# Wave 3.2: Agent Assets

*Roadmap track 3.2 (ROADMAP.md). Governing decision: [ADR-0010](../adr/0010-agent-assets-first-class.md) (Accepted). Three-layer model: discover in place → load natively → manage in-app. Parallel to track 3.1 (CLI-agent hosting) and 3.3 (MCP config propagation); see coordination points throughout.*

*This plan is self-contained. Re-verify every file:line citation against the source before implementing — line numbers are correct as of 2026-06-09.*

---

## Index

| ID | Task | Size |
|----|------|------|
| A1 | [Registry foundation](#registry-foundation) | M |
| A2 | [Discovery roots expansion](#discovery-roots-expansion) | M |
| A3 | [Non-skill asset adapters](#non-skill-asset-adapters) | M |
| A4 | [Native context injection](#native-context-injection) | S |
| A5 | [Palette surfacing](#palette-surfacing) | M |
| A6 | [Asset manager UI](#asset-manager-ui) | L |
| A7 | [Write path](#write-path) | S |

---

## Background: what already exists

Reading the source (2026-06-09) reveals the foundation is deeper than ADR-0010 implies.

**Skills subsystem** (`app/src/ai/skills/`) is the most complete piece:

- `SkillManager` (`skill_manager.rs:54`) — singleton, in-memory registry keyed by `LocalOrRemotePath`. Stores `directory_skills` (dir → skill paths), `skills_by_path`, `skills_by_name`, `bundled_skills`. File-watched; emits `SkillWatcherEvent::SkillsAdded/Deleted` via an `async_channel`.
- `SkillWatcher` (`file_watchers/skill_watcher.rs:45`) — subscribes to `HomeDirectoryWatcher`, `WarpManagedPathsWatcher`, and `RepoMetadataModel`. On construction, calls `Self::spawn_read_skills_from_directories(warp_managed_skill_dirs(), ctx)` (Warp-home skills), then creates per-provider home directory watchers for every entry in `SKILL_PROVIDER_DEFINITIONS` whose `SkillProvider` != `Warp` (`skill_watcher.rs:160-177`).
- `SKILL_PROVIDER_DEFINITIONS` (`crates/ai/src/skills/skill_provider.rs:104`) — `LazyLock<Vec<SkillProviderDefinition>>` listing ten providers in precedence order: `Agents` (`.agents/skills/`), `Warp` (`.warp/skills/`), `Claude` (`.claude/skills/`), `Codex` (`.codex/skills/`), `Cursor`, `Gemini`, `Copilot`, `Droid` (`.factory/skills/`), `Github`, `OpenCode`. Skills under `~/.claude/skills/`, `~/.codex/skills/`, `~/.agents/skills/` are therefore **already discovered and watched** for the global home-directory scope — all SKILL.md files across these roots load today.
- `home_skills_path(provider)` (`skill_provider.rs:160`) derives the home path for any provider from `SKILL_PROVIDER_DEFINITIONS`.

**Rules** already load from two paths:

- Project rules: `AGENTS.md` / `CLAUDE.md` in the repository root, via `metadata_project_rules.rs` (reads `LocalOrRemotePath`-qualified rule files; async).
- Global rules: `~/.agents/AGENTS.md`, referenced as the canonical zero-state path in `app/src/ai/facts/view/rule.rs:53` ("drop one at `~/.agents/AGENTS.md`").

**Agent profiles** — `AgentConfig` (`crates/cloud_object_models/src/cloud_agent_config.rs:14`) stores `name`, `base_model_id`, `base_prompt`, `mcp_servers`. It is a `cloud_agent_config` family in the local `CloudModel` (map §9), wrapping `GenericStringObjectId`. The CLI command surface (`agent_sdk/agent_config.rs`, `agent_sdk/profiles.rs`) lists profiles from `AIExecutionProfilesModel` via `CloudModel`.

**What is missing for ADR-0010:**

1. No unified `AssetRegistry` exposing all asset types (skills, rules, commands, agent definitions, prompts) through a single queryable + watchable surface with provenance.
2. Discovery roots cover skills comprehensively but rules are only loaded per-request (not proactively watched); Claude commands (`~/.claude/commands/`), Codex prompts (`~/.codex/` non-skills), and on-disk agent definitions outside `CloudModel` are not discovered at all.
3. Skills surface in context assembly today (via `SkillManager`). Rules surface via `metadata_project_rules.rs`. There is no palette (slash-command) surface for user-defined commands/prompts from non-Warp providers.
4. No in-app asset manager UI spanning all sources.
5. No Drive write path that targets `~/.agents` (the drive creates assets into `CloudModel` today, which are not standard-dir files the CLI agents read).

---

## Registry foundation

*Introduce `AssetRegistry`: a unified, type-tagged, file-watched registry over all asset types and all discovery roots. `SkillManager` remains the canonical store for skills; `AssetRegistry` owns the other types and vends a combined view for the UI.*

### Scope

New module `app/src/ai/asset_registry/` with:

- `AssetRegistry` singleton entity.
- `AssetRecord` enum — `Skill(SkillDescriptor)`, `Rule { path, scope, source }`, `Command { path, name, description, source }`, `AgentDefinition { path, name, source }`, `Prompt { path, name, source }`.
- `AssetSource` — `Home(SkillProvider)`, `Project(PathBuf)`, `Drive` (local `CloudModel`-backed), `Bundled`.
- `AssetRegistryEvent` — `Added(Vec<AssetRecord>)`, `Removed(Vec<AssetId>)`, `Changed(AssetId)`.

`AssetRegistry` subscribes to:
- `SkillManager` events (re-emits skills as `AssetRecord::Skill`).
- Its own per-type watchers (rules, commands, agent definitions, prompts — A2).
- `CloudModel` events for Drive-native assets (A7).

The registry exposes:
- `get_all() -> Vec<AssetRecord>` — sorted by `(type, source, name)`.
- `get_by_type(AssetType) -> Vec<AssetRecord>`.
- `get_by_source(AssetSource) -> Vec<AssetRecord>`.
- `find_by_path(path) -> Option<AssetRecord>`.

### Files touched

- `app/src/ai/asset_registry/mod.rs` (new)
- `app/src/ai/asset_registry/record.rs` (new)
- `app/src/ai/skills/skill_manager.rs` — add `SkillManager` subscription hook so `AssetRegistry` can observe `SkillWatcherEvent`.
- `app/src/ai/mod.rs` — expose `asset_registry` module.
- `app/src/lib.rs` — init `AssetRegistry` as a singleton after `SkillManager` init.

### Approach

`AssetRegistry` is a `SingletonEntity` (WarpUI model graph). It is initialized with `ctx.add_singleton_model(|ctx| AssetRegistry::new(ctx))` after `SkillManager` is up. On construction it subscribes to `SkillManager` via `ctx.subscribe_to_model`, converting each `SkillWatcherEvent` into `AssetRegistryEvent`. The existing skill storage in `SkillManager` is not duplicated — `AssetRegistry` holds only non-skill assets in its own maps; skills are forwarded from `SkillManager` on demand via `SkillManager::as_ref(ctx).get_skills_for_working_directory(...)`.

### Test spec

- Unit: construct `AssetRegistry` in a test model context, push a `SkillWatcherEvent::SkillsAdded` to `SkillManager`, assert `AssetRegistry::get_by_type(AssetType::Skill)` returns a matching record. (Pattern: `skill_manager_tests.rs` — test via `add_skill_for_testing`.)
- Unit: insert a `Rule` asset record directly, call `get_all()`, assert ordering and provenance fields.

### Done criteria

- `AssetRegistry` compiles as a singleton; `cargo test -p app` passes.
- `get_by_type(AssetType::Skill)` returns the same skills `SkillManager` reports for a given cwd.
- Zero new egress (no network calls in new code).

---

## Discovery roots expansion

*Extend the file-watcher fan-out inside `AssetRegistry` to cover rules, Claude commands, and Codex prompts at their home-directory roots.*

### Scope

Three new watcher sub-modules under `app/src/ai/asset_registry/watchers/`:

| Sub-module | Root paths watched | Asset type emitted |
|---|---|---|
| `rule_watcher.rs` | `~/.agents/AGENTS.md`, `~/.claude/CLAUDE.md`, project `AGENTS.md`/`CLAUDE.md` | `AssetRecord::Rule` |
| `command_watcher.rs` | `~/.claude/commands/` (each `.md` file is a command) | `AssetRecord::Command` |
| `prompt_watcher.rs` | `~/.codex/` (`.md` files that are not skills) | `AssetRecord::Prompt` |

Each watcher uses `HomeDirectoryWatcher` (already in use for skills — `skill_watcher.rs:131-138`) to detect creation of the root dirs, then `DirectoryWatcher` (via `repo_metadata::DirectoryWatcher`) to watch the directory itself.

**What is NOT in scope for v1:** on-disk agent definition files (e.g. `.claude/agents/*.md` agent frontmatter files, `~/.codex/agents/`) — see Risks. Formats for these must be verified against the actual on-disk layout of Claude Code and Codex before implementing; they are marked verify-at-implementation.

### Files touched

- `app/src/ai/asset_registry/watchers/mod.rs` (new)
- `app/src/ai/asset_registry/watchers/rule_watcher.rs` (new)
- `app/src/ai/asset_registry/watchers/command_watcher.rs` (new)
- `app/src/ai/asset_registry/watchers/prompt_watcher.rs` (new)
- `app/src/ai/asset_registry/mod.rs` — subscribe to new watchers in `AssetRegistry::new`.

### Approach

`rule_watcher.rs` watches the home-level rule paths using `HomeDirectoryWatcher` (already subscribed in `SkillWatcher::new_internal` at `skill_watcher.rs:131`) and `WarpManagedPathsWatcher` for the Warp-home rules path. For project rules, it subscribes to `RepoMetadataModel::RepositoryUpdated` (same hook used by `skill_watcher.rs:185`) and calls `read_project_rule_contents` (`metadata_project_rules.rs:13`) asynchronously.

`command_watcher.rs` and `prompt_watcher.rs` use the same `DirectoryWatcher` + `HomeDirectoryWatcher` pattern as `SkillWatcher::watch_home_provider_path` (`skill_watcher.rs:993`). The Claude commands directory (`~/.claude/commands/`) is a flat directory of `.md` files; each file's filename (sans extension) is the command name; the file body is the command prompt. The Codex prompts directory path and format must be verified at implementation time against the installed Codex CLI.

### Coordination point

Track 3.1 (CLI-agent hosting) accesses the same `~/.claude/commands/` and `~/.codex/` directories when it injects per-session context into hosted agent processes. A2's watchers give the registry live updates; 3.1 reads them at session-start via `AssetRegistry`. Do not duplicate the watcher logic in 3.1.

### Test spec

- Unit: write a temp `AGENTS.md` file, fire a synthetic `HomeDirectoryWatcherEvent`, assert `AssetRegistry` emits `AssetRegistryEvent::Added` with `AssetRecord::Rule` pointing to that path.
- Unit: write a temp `.md` file into a temp `commands/` dir, assert `AssetRecord::Command` with correct name.
- Integration smoke: on a machine with actual `~/.claude/CLAUDE.md`, run app init, assert `get_by_type(AssetType::Rule)` includes a record sourced from `~/.claude`.

### Done criteria

- `~/.agents/AGENTS.md`, `~/.claude/CLAUDE.md`, `~/.claude/commands/*.md`, and project `AGENTS.md`/`CLAUDE.md` files appear in `AssetRegistry` with correct `AssetSource` provenance.
- Codex prompt path populated if the directory exists.
- All existing `cargo test -p app` tests pass.

---

## Non-skill asset adapters

*Implement the per-format parsing adapters for the new asset types discovered in A2.*

### Scope

Parsing logic for three formats:

1. **Rules (AGENTS.md / CLAUDE.md):** These are already read by `metadata_project_rules.rs` for context injection. For the registry they need a lightweight parser that extracts a title (first `#`-level heading, or filename as fallback) and the full Markdown body — no new format, just structured extraction.

2. **Claude commands (`~/.claude/commands/*.md`):** Format is verified at implementation against the Claude Code docs and installed layout. Expected: each file is a Markdown document; optionally a YAML front-matter block with `description`, `allowed-tools`, `model`. The filename (sans `.md`) is the invocable command name. The body is the system prompt that Claude receives. Mark format details as verify-at-implementation if the spec has changed since training-data cutoff.

3. **Codex prompts:** Path and format must be verified at implementation. Likely `~/.codex/instructions.md` (global instructions file) based on public Codex CLI docs as of mid-2025. Do not assert format here — verify the installed Codex CLI's actual layout before parsing.

### Files touched

- `crates/ai/src/asset_formats/mod.rs` (new crate module, or sub-module of `crates/ai/src/`)
- `crates/ai/src/asset_formats/rule.rs` (new)
- `crates/ai/src/asset_formats/command.rs` (new)
- `crates/ai/src/asset_formats/prompt.rs` (new)
- `crates/ai/src/lib.rs` — expose `asset_formats` module.

### Approach

Each parser is a pure function `fn parse(path: &Path, content: &str) -> Result<AssetMetadata>` where `AssetMetadata` holds `name: String`, `description: Option<String>`, `body: String`. No network. No `unwrap` — all errors are `anyhow::Result`; parse failures produce a `log::warn` and are skipped (mirrors skill parsing in `skill_provider.rs` which uses `parse_skill_content_at_location(...).ok()?`).

Front-matter parsing for Claude commands should reuse the YAML front-matter extraction already present in `crates/ai/src/skills/` (`parse_skill` / `parse_bundled_skill`) if structurally compatible. Do not pull in a new YAML crate if one is already in the workspace.

### Test spec

- Unit per format: given a fixture file (in `crates/ai/src/asset_formats/tests/`), assert parsed `name`, `description`, and body match expected values.
- Unit: given a malformed fixture, assert parse returns `Err` (no panic).
- Unit: given a file with no front-matter, assert graceful fallback (filename as name).

### Done criteria

- All three parsers compile and pass their unit tests.
- No new crate dependencies introduced unless already in the workspace.

---

## Native context injection

*Ensure all asset types discovered by `AssetRegistry` reach the native agent's request context at the injection points that already exist.*

### What already works

Skills already flow into the request context: `SkillManager::as_ref(ctx).get_skills_for_working_directory(cwd, ctx)` is called in `app/src/ai/blocklist/block.rs:149` (import) and the result is assembled into the `RequestParams` passed to `generate_multi_agent_output` / `generate_multi_agent_output_local` (SPEC §5.2). The `ReadSkill` tool is registered in `get_supported_tools` (`app/src/ai/agent/api/impl.rs:231`) when `FeatureFlag::ListSkills.is_enabled()`.

Rules already flow: `read_project_rule_contents` (`metadata_project_rules.rs:13`) is the read path; its output is assembled into the context block assembled in `app/src/ai/block_context.rs` (block context, map §6).

### Remaining gap

Claude commands and Codex prompts have no injection path — they are passive assets (invocable from the palette, A5) rather than always-injected context. The only injection needed here is:

1. **Global rules from `~/.claude/CLAUDE.md`:** `rule.rs:53` references `~/.agents/AGENTS.md` as the global rules path but does not watch `~/.claude/CLAUDE.md` for global rules today. `AssetRegistry` now tracks it (A2); the context assembly should pull rules from `AssetRegistry::get_by_type(AssetType::Rule)` filtered to the active project scope and global scope, rather than hardcoding the `~/.agents/AGENTS.md` path.

2. **Skills from additional home roots:** already covered by `SKILL_PROVIDER_DEFINITIONS` — no gap.

### Scope

- `app/src/ai/block_context.rs` — update global-rules read to query `AssetRegistry` for all `AssetRecord::Rule` with `AssetSource::Home(_)` instead of a single hardcoded path.
- `app/src/ai/facts/view/rule.rs:53` — update zero-state text to reflect that both `~/.agents/AGENTS.md` and `~/.claude/CLAUDE.md` are recognized.

### Files touched

- `app/src/ai/block_context.rs`
- `app/src/ai/facts/view/rule.rs`

### Test spec

- Unit: place a fixture rule at a temp `~/.claude/CLAUDE.md` path, assert `AssetRegistry` includes it as a global rule, assert `block_context` picks it up in the assembled request.

### Done criteria

- A rule at `~/.claude/CLAUDE.md` appears in the native agent's context alongside `~/.agents/AGENTS.md` content.
- No regression in existing rule loading (project `AGENTS.md` still loads).
- Zero new egress.

---

## Palette surfacing

*Surface Claude commands and Codex prompts as invocable palette entries alongside skills in the existing agent input / command palette.*

### Existing surface

Warp has an agent-input command palette. Skills are shown in the `/skills` footer menu inside the agent conversation details panel (`app/src/ai/conversation_details_panel.rs:1372`). The `SkillManager` is queried for `get_skills_for_working_directory` which returns `Vec<SkillDescriptor>`. Each descriptor carries `name`, `description`, `provider`, `icon_override`.

Claude commands in `~/.claude/commands/` are slash-commands (invoked as `/command-name` in the Claude Code agent). In Drive's palette they should surface as invocable entries that prepend the command's body as a system-context injection when the user picks them, mirroring how skills are injected via `ReadSkill`.

### Scope

- `app/src/ai/skills/listed_skill.rs` — extend `SkillDescriptor` to carry an optional `CommandBody` variant, or create a parallel `PaletteEntry` enum (`Skill(SkillDescriptor)`, `Command { name, description, body, source }`, `Prompt { name, description, body, source }`) that is used throughout the palette.
- Agent-input / conversation-details palette rendering — update to pull from `AssetRegistry::get_by_type(AssetType::Command)` and `AssetType::Prompt` in addition to skills.
- `/`-prefix filter in the agent input (wherever the existing `/skills` filter is implemented) — extend to include commands and prompts.

### Coordination point

Track 3.4 (MCP host capabilities) will add MCP prompts to the same palette surface (ROADMAP §3.4). Leave the palette's item-source abstraction open: `PaletteEntry` should accommodate MCP prompts (source = `Mcp(server_name)`) added by 3.4 without changing the rendering code.

### Files touched

- `app/src/ai/skills/listed_skill.rs`
- `app/src/ai/conversation_details_panel.rs` (palette rendering)
- `app/src/ai/blocklist/block.rs` (skill/command dispatch)
- `app/src/ai/blocklist/action_model/execute/read_skill.rs` (extend to handle command-body injection)

### Test spec

- Unit: add a `Command` entry to `AssetRegistry`, assert it appears in the palette item list alongside skills.
- Unit: invoke a command entry from the palette (simulated), assert the command body is prepended to the request context.
- Integration (manual GUI): with a `.md` file in `~/.claude/commands/`, open the agent palette, type `/`, assert the command appears.

### Done criteria

- Commands from `~/.claude/commands/` appear in the agent palette with a Claude provenance icon.
- Selecting a command injects its body as context into the next request.
- Skills and MCP prompts (via A5 extension point) are not broken.

---

## Asset manager UI

*One in-app pane listing all discovered assets with provenance, supporting create/edit/delete.*

### Model on existing UI

The rules UI (`app/src/ai/facts/view/rule.rs`) is the closest analog: it lists rules with scope badges, supports add/edit/delete, and renders provenance (project-based vs global). The MCP servers settings page (`app/src/settings_view/mcp_servers_page.rs`) is another model: lists items with source provenance and an add-new flow.

Drive's existing panel (`app/src/drive/panel.rs`, `app/src/drive/index.rs`) manages cloud objects with a left-column navigation tree, main content area with item cards, and inline toolbar actions. The asset manager can follow this structural pattern.

### Scope

New settings page (or Drive panel section) `app/src/settings_view/agent_assets_page.rs` with:

- Left nav: tabs for Skills | Rules | Commands | Prompts | Agent Definitions.
- Main area: filterable list of `AssetRecord`s for the active tab, grouped by `AssetSource`.
- Each row: asset name, source provenance badge, file path, preview snippet, edit/delete buttons.
- Toolbar: "New [type]" button (opens editor; writes to `~/.agents/` via A7).
- Edit flow: opens the file in-place using Drive's existing editor (`app/src/editor/`); saves write the file in-place (discover-in-place semantics — Drive does not copy to its own store).
- Delete: removes the file from disk with a confirmation dialog (mirrors `app/src/drive/empty_trash_confirmation_dialog.rs` pattern).

"Agent Definitions" tab scope for v1: read-only listing of `AgentConfig` objects from `CloudModel` (the `cloud_agent_config` family). Surfacing on-disk agent frontmatter files (e.g. Claude Code agent files) is deferred pending format verification.

### Files touched

- `app/src/settings_view/agent_assets_page.rs` (new)
- `app/src/settings_view/mod.rs` — register new page.
- `app/src/settings_view/nav.rs` — add nav entry.
- `app/src/ai/asset_registry/mod.rs` — expose subscription API for the view to subscribe to `AssetRegistryEvent`.

### Approach

`AgentAssetsPage` is a WarpUI `View` subscribing to `AssetRegistry`. On `AssetRegistryEvent::Added/Removed/Changed` it calls `ctx.notify()` and re-renders the list. The per-tab filter is an in-view enum held in local state. Edit opens the file path via `warpui::platform::open_file_in_editor` (already used in rules view for `OpenFile(LocalOrRemotePath)` at `rule.rs:73`).

### Test spec

- Unit: construct `AgentAssetsPage` with a mocked `AssetRegistry` containing one asset of each type; assert each tab renders the correct count.
- Unit: trigger `AssetRegistryEvent::Added`, assert list updates.
- Integration (GUI): open settings → Agent Assets, assert skills from `~/.agents/skills/` are listed with "Agents" provenance badge.

### Done criteria

- Settings page opens and lists all asset types from all discovered roots.
- Provenance badges are correct (`Agents`, `Claude`, `Codex`, `Project`, `Drive`).
- Edit button opens the file in the system editor (or Drive's in-app editor).
- Delete removes the on-disk file and the registry evicts the asset within one file-watcher cycle.
- Zero new egress.

---

## Write path

*Drive-created assets write to `~/.agents/` so hosted CLI agents inherit them.*

### Scope

The "New" flow in A6 (asset manager) and any future in-app asset creation must write to:

- Skills: `~/.agents/skills/<name>/SKILL.md`
- Rules: `~/.agents/AGENTS.md` (append) or a new per-rule file under `~/.agents/rules/` (verify against ADR-0009 / track-3.1 consumption before choosing).
- Commands: `~/.agents/commands/<name>.md` (no standard yet — using `.agents` as the Drive-native write root per ADR-0010 §3).
- Prompts: `~/.agents/prompts/<name>.md`.

The write path is purely `std::fs` (no network). After writing, the existing file watcher (`SkillWatcher` / `AssetRegistry`) picks up the change within the debounce window (500 ms per `WARP_MANAGED_PATHS_WATCHER_DEBOUNCE_MILLI_SECS` at `warp_managed_paths_watcher.rs:18`).

Drive-created `AgentConfig` objects continue writing to `CloudModel` (local SQLite) as they do today. The write path here is for file-based assets only.

### Coordination point

Track 3.1 (CLI-agent hosting) will read `~/.agents/commands/` and `~/.agents/prompts/` when injecting context into hosted agents. Agree on these sub-paths with 3.1 before landing A7 to avoid a cross-track rename. If 3.1 has landed first, verify its actual read paths before writing.

### Files touched

- `app/src/ai/asset_registry/write.rs` (new) — `write_skill`, `write_command`, `write_prompt` functions.
- `app/src/settings_view/agent_assets_page.rs` — "New" button action calls write functions.
- `app/src/settings_view/agent_assets_page.rs` — new-asset editor dialog.

### Approach

Each write function: `std::fs::create_dir_all` for the parent, then `std::fs::write` the formatted file body. Use `dirs::home_dir()` for root resolution, same pattern as `home_skills_path` in `skill_provider.rs:160`. Return `anyhow::Result<PathBuf>` (the written path); log errors, surface to the UI as a toast (reuse `workspace/ToastStack` already in `rule.rs:44`).

### Test spec

- Unit: call `write_skill("my-skill", "…body…")`, assert the file exists at the expected path, assert content matches.
- Unit: call `write_skill` twice with the same name, assert idempotent (second write overwrites; does not create duplicate).
- Integration: write a skill via the UI flow, wait for the watcher debounce, assert `AssetRegistry` contains the new skill with `AssetSource::Home(SkillProvider::Agents)`.

### Done criteria

- A skill created in Drive appears in `~/.agents/skills/<name>/SKILL.md` within 1 s.
- The new file is immediately picked up by `SkillWatcher` without an app restart.
- CLI agents that read `~/.agents/skills/` (e.g. Claude Code, Codex) will find the file on their next invocation.
- Zero new egress.

---

## Coordination points summary

| Partner track | Shared surface | Contract |
|---|---|---|
| Track 3.1 (CLI-agent hosting) | `~/.agents/commands/`, `~/.agents/prompts/`, `~/.agents/skills/` | A7 write paths must match 3.1 read paths; verify before landing A7. Asset registry watcher events tell 3.1 when to re-inject context. |
| Track 3.3 (MCP config propagation) | None (ADR-0010 is the explicit inverse of ADR-0013) | Asset files are never imported-then-owned; editing in place is the propagation. No cross-track dependency. |
| Track 3.4 (MCP host capabilities) | Palette surface (A5 `PaletteEntry`) | A5 must expose an extension point for `PaletteEntry::McpPrompt` before 3.4 lands; keep the palette item enum open. |

---

## Risks and open questions

**Format verification (mitigations required before A3/A5):**
- Claude command front-matter schema: verify against the Claude Code CLI source or docs at implementation time. The plan assumes `description` and optional `allowed-tools` keys; this may have changed.
- Codex prompt file layout: `~/.codex/instructions.md` is based on public docs as of mid-2025. Run `codex --help` or inspect `~/.codex/` on the build machine before coding the parser.
- On-disk Claude agent definitions (`.claude/agents/*.md`): format unknown as of plan date; deferred from v1 scope.

**`~/.agents/rules/` vs appending to `AGENTS.md`:** the write path for rules (A7) has two reasonable options. Appending to a single `~/.agents/AGENTS.md` is the most compatible with existing CLI-agent expectations; a `rules/` subdirectory is cleaner for individual-rule CRUD. ADR-0010 does not specify; decide with track 3.1 before landing A7.

**Performance:** `AssetRegistry` runs on the main thread (WarpUI model graph). If a user has hundreds of skill files, project rescans must remain async (already the case in `SkillWatcher::spawn_read_project_skills_from_files`). Watcher fan-out across 10 provider roots is bounded; measure on the build machine before shipping.

**`AgentConfig` on-disk agent definitions:** `AgentConfig` objects today live in `CloudModel` (local SQLite). If users have agent definitions as files on disk (e.g. from the Claude Code agent SDK), they are out of v1 scope. The `Agent Definitions` tab in A6 shows `CloudModel`-backed objects only.

**Standing zero-egress gate:** this track introduces no network calls. All new code reads/writes the local filesystem or in-memory model state. The audit test (`SPEC §9`) must stay green throughout. Assert at each task's done criteria.

---

## Task ordering

```
A1 (registry foundation)
  → A2 (discovery roots expansion)      ← depends on A1 singleton
      → A3 (non-skill adapters)          ← parsing for A2 events
  → A4 (native context injection)        ← depends on A1 for rule query
  → A5 (palette surfacing)               ← depends on A2+A3 for commands/prompts
  → A6 (asset manager UI)                ← depends on A1+A2+A3; A5 not required
  → A7 (write path)                      ← depends on A6 for trigger; A2 for watcher pickup
```

A1 is the only strict blocker. A3 and A4 can progress in parallel once A2 is scaffolded. A5, A6, A7 can start once A1+A2 are done and A3 parsers are available.
