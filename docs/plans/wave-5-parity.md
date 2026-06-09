# Wave 5: Full Local Parity

*Definition of done for the Drive roadmap per [ADR-0012](../adr/0012-full-parity-definition-of-done.md). Audience: a fresh agent with full Xcode available. Assumes zero conversation history; all claims are grounded in the source files cited. Wave 5 is embarrassingly parallel — all feature tracks run concurrently once the post-strip core (Waves 1–4) is stable.*

---

## Index

| ID | Feature | Section |
|----|---------|---------|
| F01 | Blocks and commands | [Blocks and commands](#blocks-and-commands) |
| F02 | Shell completions | [Shell completions](#shell-completions) |
| F03 | Workflows | [Workflows](#workflows) |
| F04 | Notebooks | [Notebooks](#notebooks) |
| F05 | Themes | [Themes](#themes) |
| F06 | Vim mode | [Vim mode](#vim-mode) |
| F07 | Command palette | [Command palette](#command-palette) |
| F08 | Keybindings | [Keybindings](#keybindings) |
| F09 | Fuzzy match and command search | [Fuzzy match and command search](#fuzzy-match-and-command-search) |
| F10 | Syntax highlighting | [Syntax highlighting](#syntax-highlighting) |
| F11 | Markdown rendering | [Markdown rendering](#markdown-rendering) |
| F12 | LSP-backed completions | [LSP-backed completions](#lsp-backed-completions) |
| F13 | Repo metadata and git integration | [Repo metadata and git integration](#repo-metadata-and-git-integration) |
| F14 | Input classifier | [Input classifier](#input-classifier) |
| F15 | Session restoration | [Session restoration](#session-restoration) |
| F16 | Settings UI | [Settings UI](#settings-ui) |
| F17 | Drive panel | [Drive panel](#drive-panel) |
| F18 | Skills manager | [Skills manager](#skills-manager) |

---

## Parity Matrix

| ID | Feature | Primary crate / module anchors | Risk class | Size | Verification method | Known cloud coupling |
|----|---------|-------------------------------|------------|------|--------------------|--------------------|
| F01 | Blocks and commands | `crates/warp_terminal`, `crates/command`, `app/src/terminal/` | A | S | GUI smoke + PTY test | None |
| F02 | Shell completions | `crates/warp_completer/src/` | A | S | GUI: tab-complete in shell; unit tests in crate | None |
| F03 | Workflows | `app/src/workflows/`, `crates/cloud_object_models/src/workflow/`, `crates/cloud_object_persistence/` | B | M | GUI: CRUD workflows; verify CloudModel read path; verify local YAML path | CloudModel is the read repo; SyncQueue removed in Wave 1.3; `CloudPreferencesSyncer` subscribes to `SyncQueue` (`cloud_preferences_syncer.rs:30,245`) — must become inert |
| F04 | Notebooks | `app/src/notebooks/`, `crates/cloud_object_models/src/notebook/` | B | S | GUI: create/open/edit notebook offline | CloudModel read path; `NotebookManager` subscribes to `CloudModelEvent` (`notebooks/manager.rs:81`); anonymous limit gates must not block local user |
| F05 | Themes | `app/src/themes/`, `app/src/settings/theme.rs`, `app/src/appearance.rs`, `crates/warp_assets/` | B+D | M | GUI: switch theme, import iTerm/Alacritty theme, restart Drive and verify persistence | `CloudPreferencesSyncer` syncs theme preference via `SyncQueue` (`cloud_preferences_syncer.rs:30`); referral theme (`referral_theme_status.rs:9`) calls `ServerApiProvider::get_referrals_client()` — must be dead-pathed |
| F06 | Vim mode | `crates/vim/src/`, `app/src/editor/` | A | S | GUI: enable vim mode in settings; exercise normal/insert/visual/command modes | No cloud coupling found in crate |
| F07 | Command palette | `app/src/search/command_palette/`, `app/src/workspace/view.rs:13513` | A | S | GUI: open palette, run an action, search completions | No cloud coupling (searches local action registry) |
| F08 | Keybindings | `app/src/keyboard.rs:37`, `app/src/settings_view/keybindings.rs` | A | S | GUI: open keybindings settings page; remap a key; verify it persists | No cloud coupling; loaded from local file (`keyboard.rs:37`) |
| F09 | Fuzzy match and command search | `crates/fuzzy_match/src/`, `crates/warp_search_core/`, `app/src/search/` | A | S | GUI: use natural-language command search; unit tests in crates | No cloud coupling |
| F10 | Syntax highlighting | `crates/syntax_tree/src/`, `crates/languages/`, `app/src/code/` | A | S | GUI: open a code file or notebook cell; verify coloring | No cloud coupling found in crates |
| F11 | Markdown rendering | `crates/markdown_parser/src/`, `app/src/notebooks/` | A | S | GUI: render markdown in notebook or AI response | No cloud coupling found in crate |
| F12 | LSP-backed completions | `crates/lsp/src/`, `app/src/code/language_server_extension.rs` | C | L | GUI: open JS/TS/Python/Rust/Go file; trigger hover/completion; verify install flow | `install_from_github` (`crates/lsp/src/install.rs:15`) fetches from `api.github.com` — user-opt-in on-demand egress; must flow through the allowlist chokepoint at `http_client::Client::execute_inner` |
| F13 | Repo metadata and git integration | `crates/repo_metadata/src/`, `app/src/code/language_server_extension.rs` | A/C | M | GUI: open a git repo in terminal; verify status decorations; note `RemoteRepoMetadataModel` (`crates/repo_metadata/src/remote_model.rs:54`) serves SSH remote repos — acceptable if scoped to local git only | `remote_model.rs:3` documents remote-server file-tree state for SSH remotes; needs egress audit pass |
| F14 | Input classifier | `crates/input_classifier/src/`, `app/src/input_classifier.rs` | A | S | GUI: type commands and natural-language; verify routing | No cloud coupling found in crate |
| F15 | Session restoration | `app/src/workspace/view.rs:17575`, `crates/persistence/src/`, SQLite tables `windows`/`tabs`/`panels` | A | S | GUI: open tabs/panes; quit; relaunch; verify restored | SQLite tables kept (Wave 1.3); no cloud coupling |
| F16 | Settings UI | `app/src/settings_view/`, `app/src/settings/`, `app/src/settings/cloud_preferences_syncer.rs` | B+C | L | GUI: open settings, change and persist every panel; `CloudPreferencesSyncer` must not queue anything after SyncQueue removed | `CloudPreferencesSyncer` listens for `SyncQueueEvent` and calls `update_manager` (`cloud_preferences_syncer.rs:30,245`); privacy settings call `update_server_with_local_settings` (`privacy.rs:672`); `fetch_or_update_settings` (`privacy.rs:370`) fetches from server; referrals page calls `ServerApiProvider::get_referrals_client()` (`workspace/view.rs:2793`) |
| F17 | Drive panel | `app/src/drive/`, `crates/cloud_objects/`, `crates/cloud_object_models/`, `crates/cloud_object_persistence/` | B+D | L | GUI: open Drive panel; CRUD workflows/notebooks/env-vars/MCP servers/folders/AI facts; verify anonymous-user limits gone | Panel reads `CloudModel` (local) (`drive/panel.rs:22`); comment at `panel.rs:419` says "we're reliant on server checks here" — that check must be neutralized; item-count limit gates (anonymous user gates in `drive_helpers.rs:27-126`) must not apply to a local-user session; sharing dialog (`drive/sharing/`) is cloud-only, remove or hide |
| F18 | Skills manager | `app/src/ai/skills/`, `app/src/server/server_api/ai.rs:1160` | C | M | GUI: verify skills load from disk (`.warp/` and `~/.warp/workflows`); `list_skills` AIClient method must be a graceful Err stub | `list_skills` on `AIClient` trait (`server_api/ai.rs:1160`) is already a graceful `Err` stub per SPEC §5.2; local skill loading (`skill_utils.rs:89`) is disk-based; global skill fetching via remote repos needs egress audit |

---

## Risk Classes

**Class A — purely local, untouched by the strip.** The crate has no cloud imports. Verification is: build the crate clean, exercise the feature in the GUI, assert no egress. These are the lowest-risk tracks.

**Class B — reads through `CloudModel` / formerly-synced paths.** The local SQLite is the source of truth and `CloudModel` is the in-memory repository (kept per ADR-0006 / Wave 1.3). The risk is that `SyncQueue`-subscribing components (`CloudPreferencesSyncer`, `NotebookManager`) still reference the now-removed `SyncQueue` singleton — those subscriptions must compile to no-ops or be removed, not panic.

**Class C — had active cloud coupling that must be re-homed or gracefully absent.** LSP binary download via `api.github.com`, global skills fetching, `list_skills` server call, privacy-settings server push, referral-theme status call. Each needs a policy decision (allowlisted user-opt-in egress, graceful Err, or feature removal).

**Class D — account-gated surfaces.** Anonymous-user object-count limits (`drive_helpers.rs:27-126`) and the AI account gate (`settings/ai.rs:1549-1554`, already removed in Wave 1.2). With the local-user stub from Wave 1.2, `is_anonymous_user_feature_gated()` must return `false` at all call sites.

---

## Per-Feature Work Protocol

For each feature track, follow this protocol in order:

1. **Read the feature crate/module.** Confirm what it imports from removed or cloud-coupled modules. Check for `SyncQueue`, `ServerApiProvider`, `ServerApi`, `cloud_object_client`, `AuthState::is_anonymous`, `referral`, or `managed_secrets` imports.
2. **Build the isolated crate.** `cargo check -p <crate>`. If the crate is warpui-dependent, do `cargo check -p app` and look for errors in the module. With full Xcode available, a full `cargo build` is possible.
3. **Launch the GUI and exercise the feature offline.** Drive should be running with no network. Use Activity Monitor / Little Snitch / `lsof -i` to verify no outbound connections occur during the feature exercise.
4. **Record pass or defect.** Pass = feature works fully and zero unallowlisted egress. Defect = record in `.omc/notepads/wave-5-parity/issues.md` with the file:line and the failure mode.
5. **Fix forward.** Address each defect in the smallest possible change:
   - Subscription to a removed singleton → remove the subscription and its handler.
   - Server call in a local path → replace with `Err(anyhow!("not available in local mode"))` or a local fallback.
   - Anonymous-user gate → check `AuthState::is_local_user()` instead; a local user is never anonymous.
   - Egress not through the allowlist → route through `http_client::Client` (the chokepoint) or add the host to the user-opt-in allowlist with an explicit consent gate.
6. **Re-run the egress audit test.** `cargo test -p http_client --test zero_egress`. Must stay at 5/5 (or more if new assertions are added).
7. **Run the feature-specific unit tests** if the crate has them (most do — `warp_completer`, `syntax_tree`, `vim`, `fuzzy_match`, `input_classifier` all have test suites).
8. **Mark the feature complete** in the Wave 5 tracking checklist below.

---

## Defect Triage Convention

When a defect is recorded, classify it:

- **S1 — blocks GUI launch or terminal PTY.** Drop everything else; fix before starting other tracks.
- **S2 — feature completely broken offline.** Fix before the Wave 5 gate.
- **S3 — degraded UX (e.g., a settings page shows an empty referrals section).** Fix or hide before the Wave 5 gate; a clean empty state is acceptable, a panic or error dialog is not.
- **S4 — cosmetic or non-blocking.** Track; acceptable to defer post-Wave 5.

Record defects in `.omc/notepads/wave-5-parity/issues.md` with: feature ID, severity, file:line, description, fix status.

---

## Parallelization Batches

Wave 5 is embarrassingly parallel per the ROADMAP. Suggested batches (assign one engineer / agent per batch; all can start simultaneously):

**Batch 1 — pure-local crates (Class A, zero risk)**

F01, F02, F06, F07, F08, F09, F10, F11, F14, F15. These crates have no cloud imports. Work is verify-only; defects are likely absent. Estimated: 1–2 GUI smoke sessions per feature.

**Batch 2 — CloudModel-backed features (Class B)**

F03, F04, F05, F16. These share the same root cause: `CloudPreferencesSyncer` and related models still reference `SyncQueue`. A single fix to `cloud_preferences_syncer.rs` (remove the `SyncQueue::handle` subscription at line 245 and neutralize `handle_sync_queue_event`) likely unblocks all four. Coordinate: fix once, verify all four.

**Batch 3 — drive panel and account gates (Class B+D)**

F17. Depends on the Batch 2 `CloudModel` fix being clean. Additional work: audit every call to `is_anonymous_user_feature_gated()` and `anonymous_user_hit_drive_object_limit()` in `drive_helpers.rs`; with the Wave 1.2 local-user stub, these must evaluate to false. Remove or no-op the sharing dialog subtree (`app/src/drive/sharing/`) — it is pure cloud; a hidden or removed menu item is the correct local-user UX.

**Batch 4 — conditional crates with egress policy (Class C)**

F12, F13, F18. These require an explicit policy decision before implementation:

- **F12 LSP:** `install_from_github` (`crates/lsp/src/install.rs:187`) calls `api.github.com`. The egress policy decision is: user-opt-in allowed (the user explicitly clicks "Install language server"). Add `api.github.com` to the user-opt-in allowlist gated on `lsp_install_consent = true` in settings. The existing `http_client::Client` path already enforces the allowlist — just widen the allowlist entry when LSP install is triggered. After install the binary is local; no further egress.
- **F13 Repo metadata:** `RemoteRepoMetadataModel` (`crates/repo_metadata/src/remote_model.rs:48`) holds file-tree state for SSH remotes. This is not egress by Drive itself — it serves data pushed by the SSH remote server process. Verify: no Drive-initiated outbound connection; document that SSH remote support is unaffected by the egress guardrail.
- **F18 Skills:** `list_skills` is already a graceful `Err` stub per SPEC §5.2. Global skills (fetched from GitHub repos) need the same user-opt-in egress treatment as LSP: a one-time `git clone` / `git pull` the user triggers explicitly, flowing through the allowlist. No silent background fetch.

---

## Definition-of-Done Checklist

*Per ADR-0012 "full local parity as the definition of done." Cloud-dependent features (Warp Drive sync, teams, session sharing, ambient cloud agents) are explicitly out of parity scope.*

- [ ] **F01** Blocks/commands: terminal launches, PTY spawns, command blocks render, copy works.
- [ ] **F02** Completions: tab-complete commands, flags, file paths, env vars, aliases — all work offline.
- [ ] **F03** Workflows: create, edit, delete, run a parameterized workflow; local YAML workflows load; CloudModel read path works without SyncQueue.
- [ ] **F04** Notebooks: create, open, edit, save, delete a notebook; markdown and code cells render.
- [ ] **F05** Themes: built-in themes switch; custom YAML theme loads from `~/.warp/themes/`; iTerm import works; theme persists across restarts without cloud sync.
- [ ] **F06** Vim mode: normal / insert / visual / command-mode work; registers, text objects, motion commands work.
- [ ] **F07** Command palette: opens, searches actions by name, executes, closes.
- [ ] **F08** Keybindings: settings page renders; custom keybindings load from `~/.warp/keybindings.yaml`; remapped keys work.
- [ ] **F09** Fuzzy match: command search returns ranked results; natural-language command search (`warp_ai.rs:197`) works with a configured LLM key.
- [ ] **F10** Syntax highlighting: shell scripts, code blocks, notebook cells are highlighted.
- [ ] **F11** Markdown rendering: markdown in AI responses and notebooks renders headings, lists, code blocks, links.
- [ ] **F12** LSP: hover, go-to-definition, diagnostics, completions work for at least TypeScript and Python; binary install is user-opt-in and routes through the allowlist; already-installed binaries work fully offline.
- [ ] **F13** Repo metadata: git status decorations appear in prompt/blocks for a local repo; no Drive-initiated egress.
- [ ] **F14** Input classifier: natural-language input routes to AI; shell commands route to PTY; heuristic fallback fires correctly.
- [ ] **F15** Session restoration: windows, tabs, panes restore to their previous state on relaunch.
- [ ] **F16** Settings UI: all settings panels render; changes persist; no crash/error dialog on panels that formerly required a server (referrals, cloud preferences).
- [ ] **F17** Drive panel: workflows / notebooks / env-var collections / MCP servers / AI facts / folders visible and fully CRUD-able; no anonymous-user limit dialogs appear; sharing menu items are hidden or absent.
- [ ] **F18** Skills: disk-based skills (`~/.warp/`, `.warp/`) load into AI context; `list_skills` cloud path is a graceful no-op.

**Standing gates (must remain green throughout Wave 5):**

- [ ] Zero-egress audit: `cargo test -p http_client --test zero_egress` — all assertions pass (5+ tests).
- [ ] Full workspace build: `cargo build` with full Xcode — zero errors, zero warnings on changed files.
- [ ] GUI launches and terminal PTY spawns on macOS/Metal.

---

## Specific Defects to Investigate First

These are known or highly probable issues based on code reading, not yet confirmed as defects. Investigate in the first pass:

**`CloudPreferencesSyncer` referencing removed `SyncQueue`.**
`app/src/settings/cloud_preferences_syncer.rs:30` imports `SyncQueue`; line 245 subscribes to it. After Wave 1.3 removed `SyncQueue`, this either fails to compile or panics at the `::handle(ctx)` call. Fix: remove the subscription; `handle_sync_queue_event` becomes dead code and can be deleted. The syncer's local-only mode (reading `CloudModel` + writing to the local TOML file) is the path to keep. Evidence: `cloud_preferences_syncer.rs:245`.

**Anonymous-user object-count limits still active.**
`app/src/drive/drive_helpers.rs:27-126` checks `auth_manager.anonymous_user_hit_drive_object_limit()`. With the Wave 1.2 local-user stub, `is_anonymous_user_feature_gated()` (called at line 33) should return `false`. Confirm this is the case by running the Drive panel and attempting to create more than the anonymous limit of each object type. If the limit dialog appears, trace back to `AuthState::is_anonymous_user_feature_gated` and confirm it returns `false` for the local user.

**Privacy settings server push.**
`app/src/settings/privacy.rs:672` calls `update_server_with_local_settings`; line 381 calls `initialize_from_fetched_settings_or_update_settings` which fetches from the server. After Wave 2.4 (network gut), `ServerApiProvider` is removed; these calls will be dead. Confirm they do not produce panics or egress in the interim (Waves 1–4 tip). If they do, replace them with local-only no-ops before Wave 5 begins.

**Referral theme status calling `ServerApiProvider`.**
`app/src/referral_theme_status.rs:9` imports `ReferralsClient`; `workspace/view.rs:2793` fetches the referrals client from `ServerApiProvider`. This is a cloud-only feature (referral program) with no local equivalent. The correct local-user UX: remove the `ReferralThemeStatus` singleton init (if it is still present post-Wave 2.4) or replace its server call with a no-op that returns an empty referral count. The referrals settings page (`settings_view/referrals_page.rs`) should be hidden from the settings navigation.

**Drive panel server check comment.**
`app/src/drive/panel.rs:419` contains the comment "We're reliant on server checks here, since the client doesn't know how many…". Investigate what check this guards and replace it with a local count from `CloudModel`.

---

## Risks and Open Questions

**LSP egress policy.** The architecture map flags `api.github.com` as an "on-demand" exception (`architecture-map.md §5`). The question is whether on-demand means user-opt-in (acceptable) or automatic on first use (not acceptable). The plan above treats it as explicit user-opt-in: the user clicks "Install" in the LSP settings pane. If the current code auto-installs on first file open, that path must be gated on an explicit user action before the zero-egress audit can remain green with the LSP crate enabled.

**Global skills egress.** `app/src/ai/skills/global_skills_tests.rs:84` references "remote repos" for skills. If `SkillManager` silently fetches remote skill repos on startup, that is Class C egress that must be gated. Investigate `app/src/ai/skills/skill_manager.rs:156` ("In cloud environments, all skills in the working directory's location are in scope") to determine whether the remote-fetch path is reachable without a cloud session.

**`CloudPreferencesSyncer` after SyncQueue removal.** If `SyncQueue` was removed as a registered singleton in Wave 1.3, then `SyncQueue::handle(ctx)` panics at runtime (entity not found). This is an S1 defect if not already fixed. The wave-1-2 completion report (`docs/reports/wave-1-2-completion.md`) does not explicitly confirm that `CloudPreferencesSyncer`'s subscription was patched. Verify before starting Batch 2.

**Upstream churn.** ADR-0012 notes that "parity must be tracked against a moving upstream." Warp's local crates (completions, syntax highlighting, vim) may gain new features between fork date and Wave 5 completion. This plan covers the crate surface at fork time. A diff against upstream at Wave 5 start is recommended to identify any new local-only features added since the fork.

**Linux / wgpu.** ADR-0007 marks Linux as a fast-follow. Wave 5 parity is macOS/Metal first. Any feature gated on `#[cfg(target_os = "macos")]` or Metal is deferred to the Linux wave. LSP binary installation, secure storage for API keys (`warpui_extras::secure_storage`), and font rendering may differ on Linux — not in scope here.

---

## Source Cross-Reference

Key file:line anchors cited in this plan for quick re-verification:

| Anchor | Purpose |
|--------|---------|
| `app/src/workflows/local_workflows.rs:27-43` | `LocalWorkflows` YAML disk loader |
| `app/src/workflows/manager.rs:8,80` | `WorkflowManager` imports and reads `CloudModel` |
| `app/src/notebooks/manager.rs:12,81` | `NotebookManager` imports and subscribes to `CloudModel` |
| `app/src/settings/cloud_preferences_syncer.rs:30,245` | `SyncQueue` import and subscription (probable post-Wave-1.3 defect) |
| `app/src/settings/privacy.rs:370,672` | Server fetch/push in privacy settings |
| `app/src/drive/drive_helpers.rs:27-126` | Anonymous-user object-count limit gates |
| `app/src/drive/panel.rs:22,419` | `CloudModel` import; server-check comment |
| `app/src/referral_theme_status.rs:9` | `ReferralsClient` import (cloud-only) |
| `app/src/workspace/view.rs:2793` | Referrals client fetched from `ServerApiProvider` |
| `crates/lsp/src/install.rs:15,187` | `GITHUB_API_URL` constant; `install_from_github` |
| `crates/repo_metadata/src/remote_model.rs:3,54` | Remote repo metadata (SSH remotes) |
| `app/src/ai/skills/skill_manager.rs:156` | Cloud-environment skills note |
| `app/src/server/server_api/ai.rs:1160` | `list_skills` on `AIClient` trait |
| `crates/cloud_object_persistence/src/objects.rs:445,472` | `mark_object_as_synced` / `increment_retry_count` (no-ops post-Wave-1.3) |
