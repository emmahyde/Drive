# Wave 3 CLI Agent Hosting

*Governing decision: [ADR-0009](../adr/0009-cli-agent-integration-depth.md) (Accepted 2026-06-09) — hybrid chassis + per-agent escalation to richest verified structured surface.*

*Audience: a fresh agent on a machine with full Xcode. Prior waves (0–2) completed per-crate; this wave has a full workspace build + GUI run available. Assume zero conversation history.*

---

## Index

| ID | Task | Size |
|----|------|------|
| [T1](#strip-server-coupling) | Strip server coupling | M |
| [T2](#local-envelope-persistence) | Local envelope persistence | M |
| [T3](#harnesssupportclient-local-impl) | `HarnessSupportClient` local impl | S |
| [T4](#parity-bar-acceptance-tests) | Parity-bar acceptance tests | M |
| [T5](#claude-surface-verification) | Claude surface verification | S |
| [T6](#codex-surface-verification) | Codex surface verification | S |
| [T7](#pi-harness-net-new) | `pi` harness net-new | L |
| [T8](#budget-accounting-hooks) | Budget accounting hooks | S |

---

## Prerequisites

Wave 2 gate must be green before Wave 3 starts:

- `cargo test -p ai` passes.
- `cargo test -p http_client --test zero_egress` passes (the standing gate — must stay green throughout this wave).
- `ApiKeyManager` is the API-key source (`app/src/lib.rs:1336`); `ManagedSecretValue` injection into harnesses replaced with `ApiKeys` fields per SPEC §5.6.

Wave 3.1 (this plan) is independent of Wave 3.4 (MCP host capabilities); it may start during Wave 2 because it requires no native AI. MCP config propagation (ROADMAP 3.3, specified in [wave-3-mcp.md](wave-3-mcp.md) tasks C1/C2) depends on T1–T4 being complete — the harness per-session config writers (`serialize_claude_mcp_config`, `write_codex_mcp_servers`) that C1/C2 build on are established here.

---

## Harness architecture: what exists

The `ThirdPartyHarness` chassis in `app/src/ai/agent_sdk/driver/harness/` (read on Wave 3 start; re-verify line numbers before touching) provides:

- **`ThirdPartyHarness` trait** (`mod.rs:124`): `harness()`, `cli_agent()`, `validate()`, `auth_check_command()`, `runtime_error_patterns()`, `fetch_resume_payload()`, `build_runner()`.
- **`HarnessRunner` trait** (`mod.rs:471`): `start()`, `save_conversation()`, `exit()`, `handle_session_update()`, `cleanup()`. The state machine is `Preexec → Running`.
- **`HarnessKind` enum** (`mod.rs:200`): `Oz`, `ThirdParty(Box<dyn ThirdPartyHarness>)`, `Unsupported`. The `harness_kind()` factory (`mod.rs:231`) maps `Harness::Claude → ClaudeHarness`, `Harness::Codex → CodexHarness`, `Harness::Gemini → GeminiHarness`; `Pi` is absent — net-new.
- **`ResumePayload` enum** (`mod.rs:58`): `Claude(ClaudeResumeInfo)`, `Codex(CodexResumeInfo)`.

Claude harness lifecycle (`claude_code.rs`): `prepare_claude_environment_config` writes `.claude.json` + `settings.json` (`claude_code.rs:622`); `ClaudeHarnessRunner::new` builds the `claude --session-id <uuid> --dangerously-skip-permissions < prompt_path` command (`claude_code.rs:196`); `start()` calls `create_external_conversation` then `execute_command` (`claude_code.rs:454`); `save_conversation()` calls `upload_transcript` + `upload_current_block_snapshot` (`claude_code.rs:535`).

Codex harness lifecycle (`codex.rs`): `prepare_codex_environment_config` writes `~/.codex/auth.json` + `config.toml` (`codex.rs:506`); `CodexHarnessRunner::new` builds the `codex --dangerously-bypass-approvals-and-sandbox` command (`codex.rs:172`); same `start → save` pattern with GCS upload (`codex.rs:292`).

Gemini harness (`gemini.rs`): thinner; no resume, no transcript upload today.

---

## Server coupling inventory

All Warp-server touchpoints the plan must strip. Every line cited was read 2026-06-09.

### Transcript upload path

Both `ClaudeHarnessRunner::save_conversation` and `CodexHarnessRunner::save_conversation` call:

1. `upload_transcript(client, conversation_id, ...)` — reads the local JSONL, serializes the envelope, posts to `client.get_transcript_upload_target(&conversation_id)` which is a presigned GCS URL (`harness_support.rs:184`). Upload lands on GCS/backend, not local disk.
2. `upload_current_block_snapshot(...)` → `client.get_block_snapshot_upload_target(...)` followed by `upload_to_target(client.http_client(), &target, body)` (`mod.rs:567`, `harness_support.rs:190`).

These are the primary egress paths this wave cuts.

### External conversation creation

Both harnesses call `self.client.create_external_conversation(FORMAT)` in `start()` — a POST to `app.warp.dev` that mints a server-side conversation ID (`harness_support.rs:181`). The returned `AIConversationId` then keys all subsequent uploads. In Drive, this ID must be generated locally; there is no server record to create.

### Server URL injection

`task_env_vars_for_harness_name` (`mod.rs:309`) injects `SERVER_ROOT_URL_OVERRIDE_ENV`, `WS_SERVER_URL_OVERRIDE_ENV`, and `SESSION_SHARING_SERVER_URL_OVERRIDE_ENV` into the child process env when `ChannelState::channel().allows_server_url_overrides()` is true (`mod.rs:365`). In the Drive channel these vars point at nothing; the conditional must be removed or the Drive channel must set `allows_server_url_overrides() → false`. The simpler path: gate the block on `!cfg!(feature = "drive")` or rename to a Drive-safe no-op.

### `HarnessSupportClient` trait dependency

`ThirdPartyHarness::build_runner` takes `Arc<ServerApi>` directly (`mod.rs:189`). `ServerApi` is the sole `HarnessSupportClient` implementor. The parameter is cast to `Arc<dyn HarnessSupportClient>` inside each runner's `new()`. Breaking the `Arc<ServerApi>` dependency requires a local implementation (see [T3](#harnesssupportclient-local-impl)).

### `fetch_resume_payload` path

Both Claude and Codex `fetch_resume_payload` call `fetch_transcript_envelope` → `client.fetch_transcript()` to retrieve a stored envelope from the server (`mod.rs:94`). In Drive, the envelope is read from the local store instead (see [T2](#local-envelope-persistence)).

### Wave 2.5 already completed

SPEC §5.6 records that `ManagedSecretValue` injection into harnesses has been replaced with `ApiKeys` fields from `ApiKeyManager` — `app/src/ai/agent_sdk/driver/harness/mod.rs:18` import of `ManagedSecretValue` is gone. Verify the SPEC §5.6 inventory is fully applied before starting T1; do not assume it is done without checking the compile output.

---

## Transcript layout on disk

`claude_transcript.rs` documents the full on-disk layout (read 2026-06-09):

- Main session JSONL: `~/.claude/projects/<encoded_cwd>/<uuid>.jsonl` (`claude_transcript.rs:107`).
- Subagent JSONLs: `~/.claude/projects/<encoded_cwd>/<uuid>/subagents/*.jsonl` (`claude_transcript.rs:126`).
- Per-agent TODO lists: `~/.claude/todos/<uuid>-agent-*.json` (`claude_transcript.rs:148`).
- Session index: `~/.claude/sessions-index.json` — keyed by session UUID, used by `claude --resume` (`claude_transcript.rs:238`).

`read_envelope` and `write_envelope` already implement this layout fully (`claude_transcript.rs:113, 194`). The existing code is the integration surface; `upload_transcript` wraps it in a server round-trip that is the only part being replaced.

Codex layout (`codex_transcript.rs`): `~/.codex/sessions/YYYY/MM/DD/rollout-<ts>-<uuid>.jsonl` — `codex_sessions_root()`, `find_session_file()`, `write_envelope()` already handle rehydration.

---

## Strip server coupling

*Depends on: Wave 2 gate, SPEC §5.6 fully applied.*

### Scope

Remove or replace all server-egress calls made by the harness chassis on behalf of Drive. The zero-egress test must stay green after this task.

### Approach

**Step 1 — replace `Arc<ServerApi>` in `build_runner` signatures.**

Change `ThirdPartyHarness::build_runner` signature at `mod.rs:189` to accept `Arc<dyn HarnessSupportClient>` in place of `Arc<ServerApi>`. All three harnesses (`claude_code.rs:128`, `codex.rs:105`, `gemini.rs:55`) cast the arg to `Arc<dyn HarnessSupportClient>` internally — move that cast to the call site in `driver.rs`. Compilation errors guide the remaining changes.

**Step 2 — remove server URL injection.**

In `task_env_vars_for_harness_name` (`mod.rs:309`), delete the block at `mod.rs:365-385` that injects `SERVER_ROOT_URL_OVERRIDE_ENV`, `WS_SERVER_URL_OVERRIDE_ENV`, `SESSION_SHARING_SERVER_URL_OVERRIDE_ENV`. These URLs have no meaning in Drive. The parent-bridge and OZ_RUN_ID env vars are unrelated to egress and are untouched.

**Step 3 — stub `upload_block_snapshot` / `upload_current_block_snapshot`.**

At `mod.rs:568`, `upload_block_snapshot` currently calls `client.get_block_snapshot_upload_target()` and `upload_to_target()`. Replace with a local write: serialize the `SerializedBlock` JSON to `~/.drive/snapshots/<conversation_id>.json`. Keep the function signature and return type unchanged so callers compile.

**Step 4 — suppress `upload_transcript` GCS path.**

In `claude_code.rs:597`, `upload_transcript` calls `client.get_transcript_upload_target()` then `upload_to_target()`. Replace with a local write to the `LocalEnvelopeStore` introduced in [T2](#local-envelope-persistence). The transcript is already assembled via `read_envelope`; the change is in the destination only.

In `codex.rs:436`, same replacement.

### Files touched

- `app/src/ai/agent_sdk/driver/harness/mod.rs` (sig change, URL env removal, block-snapshot local write)
- `app/src/ai/agent_sdk/driver/harness/claude_code.rs` (upload_transcript → local store)
- `app/src/ai/agent_sdk/driver/harness/codex.rs` (upload_transcript → local store)
- `app/src/ai/agent_sdk/driver/harness/gemini.rs` (sig change only)
- `app/src/ai/agent_sdk/driver.rs` (call-site cast change)

### Test spec

- `cargo test -p http_client --test zero_egress` green.
- Add a unit test `harness::tests::no_server_url_env_vars_in_drive_channel` asserting that `task_env_vars(None, None, Harness::Claude)` does not contain `SERVER_ROOT_URL_OVERRIDE_ENV`, `WS_SERVER_URL_OVERRIDE_ENV`, or `SESSION_SHARING_SERVER_URL_OVERRIDE_ENV`.
- Existing `mod_tests.rs` suite passes.

### Done criteria

- `app/` compiles.
- Zero-egress test green.
- No `upload_to_target` call reachable from any harness save path at runtime.

---

## Local envelope persistence

*Depends on: [Strip server coupling](#strip-server-coupling).*

### Scope

Define `LocalEnvelopeStore` — the local persistence destination for harness transcript envelopes, replacing GCS. Envelopes are written to local SQLite via the `CloudModel` / `cloud_object_persistence` infrastructure (ADR-0006) or to a Drive-specific subdirectory; the key design choice is which path fits the local store's existing object families.

The `cloud_object_models` already manages `cloud_agent_config` and `mcp` object families (`architecture-map.md §9`). Transcript envelopes are session artifacts, not config objects; they fit better as a Drive-managed file store than a `CloudModel` family. Design: write envelopes to `~/.drive/transcripts/<agent>/<conversation_id>.json` and record the path in the `agent_conversations` table.

The `agent_conversations` table schema is verified at `crates/persistence/src/schema.rs:11`:

```
agent_conversations (id)
    id                Integer  PRIMARY KEY
    conversation_id   Text     (the local UUID string)
    conversation_data Text     (existing Oz task data — not used for transcript path)
    last_modified_at  Timestamp
```

There is no `transcript_path` column. A Diesel migration must add one. Include the following migration SQL in a new file `crates/persistence/migrations/<timestamp>_add_transcript_path/up.sql`:

```sql
ALTER TABLE agent_conversations ADD COLUMN transcript_path TEXT;
```

And `down.sql`:

```sql
-- SQLite does not support DROP COLUMN on older versions; mark as intentionally irreversible.
SELECT 1;
```

`LocalEnvelopeStore` reads/writes the JSON file at the path stored in `transcript_path`. The `conversation_id` column is the lookup key (Text, matches the locally-generated UUID string). `conversation_data` is left untouched — it carries existing Oz task data used by other paths.

### Approach

1. **Define `LocalEnvelopeStore`** in `crates/ai/src/local_envelope.rs`:

   ```rust
   pub struct LocalEnvelopeStore { base_dir: PathBuf }
   impl LocalEnvelopeStore {
       pub fn new(drive_data_dir: PathBuf) -> Self { ... }
       pub fn write_claude(&self, conversation_id: &AIConversationId,
                           envelope: &ClaudeTranscriptEnvelope) -> Result<PathBuf>;
       pub fn read_claude(&self, conversation_id: &AIConversationId)
                          -> Result<ClaudeTranscriptEnvelope>;
       pub fn write_codex(&self, conversation_id: &AIConversationId,
                          envelope: &CodexTranscriptEnvelope) -> Result<PathBuf>;
       pub fn read_codex(&self, conversation_id: &AIConversationId)
                         -> Result<CodexTranscriptEnvelope>;
   }
   ```

   The `base_dir` is `~/.drive/transcripts/`. Files are named `<agent>/<conversation_id>.json`.

2. **Inject `Arc<LocalEnvelopeStore>`** into `ClaudeHarnessRunner` and `CodexHarnessRunner` as a field, populated from `LocalAIClient`'s context at construction time.

3. **Replace server fetch in `fetch_resume_payload`**: instead of calling `fetch_transcript_envelope` → `client.fetch_transcript()`, call `local_store.read_claude(conversation_id)` / `read_codex(conversation_id)`.

4. **Generate `AIConversationId` locally**: in `start()`, replace `client.create_external_conversation(FORMAT).await` with `AIConversationId::from(Uuid::new_v4())`. The id is stored in the runner state as before and keys local transcript writes.

### Files touched

- `crates/ai/src/local_envelope.rs` (new)
- `crates/ai/src/lib.rs` (mod declaration)
- `app/src/ai/agent_sdk/driver/harness/claude_code.rs`
- `app/src/ai/agent_sdk/driver/harness/codex.rs`
- `app/src/ai/agent_sdk/driver/harness/mod.rs`

### Test spec

- Unit: `LocalEnvelopeStore::write_claude` + `read_claude` round-trip with a minimal fixture envelope in a temp dir.
- Unit: `LocalEnvelopeStore::write_codex` + `read_codex` round-trip.
- Integration: start a Claude harness runner against a mock terminal in `claude_code_tests.rs`; assert that after `save_conversation(SavePoint::Final, ...)` the envelope file exists on disk and parses correctly.
- Zero-egress gate stays green.

### Done criteria

- Resume reads from local store; start generates a local UUID.
- No network call made during `save_conversation` or `fetch_resume_payload`.
- Round-trip tests pass.

---

## `HarnessSupportClient` local impl

*Depends on: [Strip server coupling](#strip-server-coupling), [Local envelope persistence](#local-envelope-persistence).*

### Scope

Provide a `LocalHarnessSupportClient` that implements `HarnessSupportClient` without touching the network, so the harness machinery compiles and runs when `ServerApi` is not present (post-Wave-2.4 network gut).

### Approach

Create `crates/ai/src/local_harness_client.rs`:

```rust
pub struct LocalHarnessSupportClient {
    http_client: Arc<http_client::Client>,
    envelope_store: Arc<LocalEnvelopeStore>,
}
```

Implement `HarnessSupportClient`:

- `create_external_conversation` → `Ok(AIConversationId::from(Uuid::new_v4()))`.
- `get_transcript_upload_target` → `Err(anyhow!("not supported in local mode"))` (callers replaced in T1/T2 before this is ever reached).
- `get_block_snapshot_upload_target` → same `Err` pattern.
- `resolve_prompt` → return the prompt unchanged (no server-side skill resolution in local mode; system prompt + context pass through as-is).
- `report_artifact`, `notify_user`, `finish_task`, `report_clean_shutdown`, `report_error_shutdown`, `get_snapshot_upload_targets` → `Ok(())` / local log.
- `http_client()` → `&self.http_client`.
- `fetch_transcript(&self) -> Result<bytes::Bytes>` — the real trait signature (`harness_support.rs:237`) takes no `conversation_id`: the server resolves the conversation from the ambient task context. In the local implementation there is no ambient task context, so the runner must supply the id by another means. **Design choice: carry `conversation_id` as a field on `LocalHarnessSupportClient`, set at construction time by the runner's `start()` after the local UUID is generated.** The alternative — widening the trait to add a `conversation_id` parameter — would require changing the `ServerApi` impl and all mock impls; it is disproportionate for a seam that is trivially set at construction. Implement as: `fn fetch_transcript(&self) -> Result<bytes::Bytes> { self.envelope_store.read_bytes(&self.conversation_id) }` where `conversation_id: AIConversationId` is set via a `set_conversation_id(&self, id: AIConversationId)` method (using `OnceLock<AIConversationId>`) called from `start()` after generating the local UUID. `LocalEnvelopeStore::read_bytes` returns the raw JSON bytes of the stored envelope file.

Inject `LocalHarnessSupportClient` at the `driver.rs` call site in place of `Arc<ServerApi>`.

### Files touched

- `crates/ai/src/local_harness_client.rs` (new)
- `crates/ai/src/lib.rs` (mod declaration)
- `app/src/ai/agent_sdk/driver.rs` (injection)

### Test spec

- Unit: each `LocalHarnessSupportClient` method compiles and returns the expected Ok/Err.
- `cargo test -p ai` passes.

### Done criteria

- `app/` compiles with `ServerApi` removed from harness construction path.
- All `HarnessSupportClient` methods have a non-panicking local implementation.

---

## Parity-bar acceptance tests

*Depends on: T1, T2, T3.*

The parity bar (ADR-0009) requires per-agent testable evidence of: native task/block rendering, session resume, MCP + asset config propagation, budget accounting hooks. This task defines and implements the acceptance test matrix. Full GUI runs are available on this machine.

### Per-agent test matrix

Each row must pass before the corresponding agent is declared parity-complete.

| Agent | Native rendering | Session resume | MCP propagation | Budget hook |
|-------|-----------------|----------------|-----------------|-------------|
| Claude | T4-C-R (below) | T4-C-RS | T4-C-MCP | T4-C-BUD |
| Codex | T4-X-R | T4-X-RS | T4-X-MCP | T4-X-BUD |
| Gemini | T4-G-R | n/a (no resume today) | T4-G-MCP | T4-G-BUD |
| pi | deferred to [T7](#pi-harness-net-new) | deferred | deferred | deferred |

### Test definitions

**T4-C-R (Claude native rendering)**
Start a Claude harness session against a mock terminal driver in `claude_code_tests.rs`. Assert that `start()` transitions state to `Running` and that the command handle's `block_id` is populated. Assert that `save_conversation(Final, ...)` writes a non-empty envelope file to `LocalEnvelopeStore`. Rendering depth (native task/block UI) is verified by the GUI smoke test in the full-workspace run: launch Drive, open a Claude agent session, confirm a task block appears in the agent panel.

**T4-C-RS (Claude session resume)**
Write a minimal `ClaudeTranscriptEnvelope` into `LocalEnvelopeStore` with a known `session_id`. Call `ClaudeHarness::fetch_resume_payload(conversation_id, local_client)`. Assert `Ok(Some(ResumePayload::Claude(info)))` where `info.session_id` matches. Assert `write_envelope` re-creates the jsonl under `~/.claude/projects/` and `write_session_index_entry` upserts the session index.

**T4-C-MCP (Claude MCP propagation)**
Construct a `HashMap<String, JSONMCPServer>` with one stdio and one HTTP server. Call `serialize_claude_mcp_config` (`claude_code.rs:812`). Assert the JSON output contains `mcpServers` with both entries and correct `type` tags. This verifies the per-session config write path from the harness. The full ADR-0013 import-then-own propagation (Drive registry → per-client fan-out) is specified in [wave-3-mcp.md](wave-3-mcp.md) tasks C1/C2 and depends on this test passing first.

**T4-C-BUD (Claude budget hook)**
Assert that `LocalHarnessSupportClient` exposes an observable count of "tokens consumed" incremented per `save_conversation` call. The hook interface is defined in [T9](#budget-accounting-hooks); this test wires it to the Claude runner and asserts a non-zero count after one completed save. Enforcement is deferred to Wave 4; the hook must exist and fire.

Tests T4-X-R/RS/MCP/BUD follow the same pattern against `codex_tests.rs` with Codex-specific assertions (`write_codex_mcp_servers` in `codex.rs:829` is the MCP adapter).

Tests T4-G-R/MCP/BUD follow for Gemini (no resume variant).

### Files touched

- `app/src/ai/agent_sdk/driver/harness/claude_code_tests.rs`
- `app/src/ai/agent_sdk/driver/harness/codex_tests.rs`
- `app/src/ai/agent_sdk/driver/harness/gemini_tests.rs`
- `crates/ai/src/local_harness_client.rs` (budget hook surface)

### Done criteria

- All matrix cells in the table above either pass or are explicitly deferred with a filed note.
- GUI smoke test run documented in the worklog.

---

## Claude surface verification

*Candidate surfaces (unverified — this task's job is to verify them): `claude -p --output-format stream-json` (headless streaming), Claude Agent SDK (if installed). Do NOT assume either works without running the verification protocol.*

### Verification protocol

On the implementing agent's machine:

1. Run `claude --version` and record the version string.
2. Run `claude -p "echo hello" --output-format stream-json` and capture the output. Record whether it produces valid newline-delimited JSON and what the top-level event schema is.
3. Check if the `@anthropic-ai/sdk` npm package or a Rust `anthropic` crate is installed/available in the project.
4. Record findings in SPEC §5.3 (replace the scaffold comment with the verified surface description).

### Decision rule

- If `--output-format stream-json` produces structured JSON with stable event types matching Drive's `ResponseEvent` stream (Init / content delta / tool call / finish): escalate Claude harness to parse this output instead of reading `~/.claude` jsonl post-run. This gives mid-turn block rendering.
- If the output format is unstable or absent: stay on chassis. Document the version and the gap.
- Agent SDK: if available and exposes a Rust or FFI binding, evaluate as a longer-term escalation target; do not block chassis work on it.

### Files touched

- `docs/SPEC.md` §5.3 (update scaffold → verified surface)
- `app/src/ai/agent_sdk/driver/harness/claude_code.rs` (add escalated path if verified)

### Done criteria

- SPEC §5.3 has a verified, dated entry for Claude surface (not "scaffold").
- Either: escalated path implemented and covered by T4-C-R/RS, or explicit deferral with version string recorded.

---

## Codex surface verification

*Candidate surfaces (unverified): `codex exec --json`, Codex app-server mode. Do NOT assume either works without running the verification protocol.*

### Verification protocol

1. Run `codex --version` and record.
2. Run `codex exec --json "echo hello"` if the subcommand exists; capture output schema.
3. Check for an app-server flag (`codex --app-server` or similar) that exposes a local HTTP/IPC surface.
4. Record findings in SPEC §5.3.

### Decision rule

Same structure as [Claude surface verification](#claude-surface-verification): escalate if a stable JSON output surface is verified; stay on chassis if not.

### Files touched

- `docs/SPEC.md` §5.3
- `app/src/ai/agent_sdk/driver/harness/codex.rs` (escalated path if verified)

### Done criteria

- SPEC §5.3 has a verified, dated entry for Codex.

---

## `pi` harness net-new

*Depends on: T1–T4 (chassis patterns established). `pi`/`omp` is confirmed net-new — not in `Harness` enum, not in `harness_kind()` factory (`mod.rs:231`).*

*Candidate surfaces (unverified): pi RPC mode, pi SDK. Verification required before choosing integration depth.*

### Scope

Add `Harness::Pi` and `CLIAgent::Pi` variants; implement `PiHarness` + `PiHarnessRunner` on the same chassis as Claude/Codex; verify and optionally escalate to a structured surface.

### Surface verification protocol

1. Run `pi --version` (or `omp --version`) and record.
2. Check for a `--json` or `--stream` output flag.
3. Check for a local RPC socket or HTTP server mode.
4. Determine pi's on-disk session format (if any) — analogous to `~/.claude` jsonl or `~/.codex/sessions`.
5. Record in SPEC §5.3.

### Approach

**Step 1 — enum extension.**

In `warp_cli` (wherever `Harness` and `CLIAgent` are defined): add `Pi` variant to both enums. Confirm the crate path by searching for `enum Harness` in the workspace.

**Step 2 — `PiTranscriptEnvelope`.**

Create `app/src/ai/agent_sdk/driver/harness/pi_transcript.rs`. Mirror `claude_transcript.rs`/`codex_transcript.rs` structure: `PiTranscriptEnvelope` (serialize/deserialize), `PiResumeInfo`, `pi_config_dir()`, `read_envelope()`, `write_envelope()`. The exact fields depend on pi's on-disk format — discover during verification step.

**Step 3 — `PiHarness` + `PiHarnessRunner`.**

Create `app/src/ai/agent_sdk/driver/harness/pi.rs`. Implement `ThirdPartyHarness` for `PiHarness`:

- `harness()` → `Harness::Pi`.
- `cli_agent()` → `CLIAgent::Pi`.
- `install_docs_url()` → pi install URL (determine during verification).
- `auth_check_command()` → `pi auth status` or equivalent (verify).
- `runtime_error_patterns()` → populate from observed pi error strings during verification.
- `build_runner()` → construct `PiHarnessRunner`:
  - Write a temp prompt file (same pattern as Claude: `write_temp_file`).
  - Prepare pi's config dir (equivalent of `prepare_claude_environment_config`): trust the working directory, inject MCP servers in pi's config format.
  - Build the CLI command: `pi <flags> < prompt_path`. Flags depend on the surface verification result.

Implement `HarnessRunner` for `PiHarnessRunner`:

- `start()` → generate local `AIConversationId`, execute command via terminal driver.
- `save_conversation()` → read pi's session JSONL from disk, write to `LocalEnvelopeStore` via `local_store.write_pi(conversation_id, envelope)`.
- `exit()` → send pi's exit command (determine during verification).
- `handle_session_update()` → capture pi session ID from `CLIAgentSessionsModel` (same pattern as Codex `codex.rs:363`).
- `cleanup()` → drop any temp state.

Add `ResumePayload::Pi(PiResumeInfo)` to the enum in `mod.rs:58` and `TryFrom` impl.

**Step 4 — register in factory.**

In `harness_kind()` (`mod.rs:231`): add `Harness::Pi => Ok(HarnessKind::ThirdParty(Box::new(PiHarness)))`. The arm must go before `Harness::Unknown` — `Unknown` is the catch-all error arm at the bottom of the match (`mod.rs:238`). The match is exhaustive; omitting the new variant produces a compile error that enumerates every site needing the arm, so the compiler guides the remaining changes across the codebase.

**Step 5 — MCP config adapter.**

In `pi.rs`: implement `serialize_pi_mcp_config` in whatever format pi's config expects. If pi uses the same `--mcp-config` JSON flag as Claude, reuse `serialize_claude_mcp_config`; if it uses a TOML/YAML config file, follow the Codex TOML pattern (`codex.rs:656`).

### Files touched

- `warp_cli/src/...` (Harness + CLIAgent enum extensions — find exact paths)
- `app/src/ai/agent_sdk/driver/harness/pi_transcript.rs` (new)
- `app/src/ai/agent_sdk/driver/harness/pi.rs` (new)
- `app/src/ai/agent_sdk/driver/harness/pi_tests.rs` (new)
- `app/src/ai/agent_sdk/driver/harness/mod.rs` (ResumePayload variant, factory arm, mod declaration)
- `docs/SPEC.md` §5.3

### Test spec

Parity bar matrix for pi (parallel to T4):

| Test | Assertion |
|------|-----------|
| T7-P-R (rendering) | `start()` transitions to `Running`; GUI smoke: task block appears |
| T7-P-RS (resume) | write envelope to local store; `fetch_resume_payload` reads it back |
| T7-P-MCP (MCP) | `serialize_pi_mcp_config` produces valid output for one stdio + one HTTP server |
| T7-P-BUD (budget) | budget hook fires after save |

### Done criteria

- `cargo build -p app` with pi enabled compiles.
- T7 test matrix passes.
- SPEC §5.3 pi entry is not scaffold.

---

## Budget accounting hooks

*Depends on: T3. Per ADR-0014.*

ADR-0014 defers enforcement to Wave 4 but requires budget hooks to exist and fire in Wave 3. The hook surface is the implementation target here; the policy enforcement (hard stop on exhaustion) is Wave 4.2.

### Scope

Define a `BudgetAccountingHook` trait and wire it into `LocalHarnessSupportClient` so that each `save_conversation` call records an observable usage event. Native per-run CLI budget controls are not available (ADR-0014: validated — Claude Code's controls are account/monthly-level; per-run enforcement needs a proxy or usage-parsing layer). The hook is the usage-parsing fallback foundation.

### Approach

1. In `crates/ai/src/budget.rs` (new), define:

   ```rust
   pub trait BudgetAccountingHook: Send + Sync {
       fn record_session_save(&self, agent: &str, conversation_id: &AIConversationId,
                              envelope_size_bytes: usize);
   }
   pub struct LoggingBudgetHook;
   impl BudgetAccountingHook for LoggingBudgetHook {
       fn record_session_save(...) { log::info!(...) }
   }
   ```

   Token counting from envelope content is a Wave 4 refinement; Wave 3 records byte-level proxies.

2. Add `Arc<dyn BudgetAccountingHook>` as a field of `LocalHarnessSupportClient`. Wire to `AIRequestUsageModel` (`app/src/lib.rs:1296`) as a forwarding observer in Wave 4; for Wave 3, wire `LoggingBudgetHook`.

3. Call `hook.record_session_save(agent, conversation_id, bytes.len())` in `ClaudeHarnessRunner::save_conversation`, `CodexHarnessRunner::save_conversation`, and the forthcoming `PiHarnessRunner::save_conversation`.

### Files touched

- `crates/ai/src/budget.rs` (new)
- `crates/ai/src/lib.rs` (mod declaration)
- `crates/ai/src/local_harness_client.rs`
- `app/src/ai/agent_sdk/driver/harness/claude_code.rs`
- `app/src/ai/agent_sdk/driver/harness/codex.rs`

### Test spec

- Unit: mock `BudgetAccountingHook` is called exactly once per `save_conversation(Final, ...)`.
- Compilation check: `AIRequestUsageModel` observer interface exists and is plumbed (even if no-op) before Wave 4 enforcement.

### Done criteria

- `record_session_save` fires for every `SavePoint::Final` save on Claude and Codex runners.
- `LoggingBudgetHook` produces a log line with agent name + byte count.

---

## Ordering and dependency graph

```
Wave 2 gate (green)
    │
    ├─ T1 Strip server coupling
    │       │
    │       ├─ T2 Local envelope persistence
    │       │       │
    │       │       └─ T3 HarnessSupportClient local impl
    │       │               │
    │       │               └─ T4 Parity-bar acceptance tests ──┬─ T5 Claude surface verification
    │       │                                                    └─ T6 Codex surface verification
    │       │
    │       └─ T8 Budget accounting hooks (parallel with T2)
    │
    └─ T7 pi harness (parallel after T1; full after T4)
```

T5 and T6 can start as soon as a machine with the CLI installed is available; they do not require T1–T4 to be complete. T7 can start structurally after T1 (the chassis patterns are established); the surface verification step is independent of T1. MCP config propagation (ROADMAP 3.3) is tracked in [wave-3-mcp.md](wave-3-mcp.md) and depends on T4 being complete.

---

## Zero-egress standing gate

`cargo test -p http_client --test zero_egress` must stay green at every commit touching the harness layer. This test is the definition-of-done check for anything touching the network (ROADMAP Wave 1 gate). The harness's own provider traffic (e.g. Claude talking to `api.anthropic.com`) is the user's choice and outside Drive's egress guarantee per SPEC §8 trust boundary, but Drive-originated upload paths (`get_transcript_upload_target`, `get_block_snapshot_upload_target`, `create_external_conversation`) must be gone before T1 is complete.

Explicit negative assertions to add in the audit test (additive to existing):

- `app.warp.dev` (all paths) — must not be contacted.
- `storage.googleapis.com` / GCS presigned URL patterns — must not be contacted by any harness save path.
- The `iamcredentials.googleapis.com` negative assertion is already specified in SPEC §5.6.

---

## Risks

| Risk | Likelihood | Impact | Mitigation |
|------|-----------|--------|------------|
| Claude/Codex CLI surface churns between verification and GA | High | Medium | Chassis is the fallback; escalation is additive, never load-bearing |
| `Harness`/`CLIAgent` enum lives in `warp_cli` crate; adding `Pi` variant requires understanding its downstream match exhaustiveness | Medium | Low | `grep -rn "Harness::"` before touching; compile errors are the guide |
| pi's on-disk session format is undocumented | High | Medium | Chassis works without transcript resume; resume is a parity-bar item but not a launch blocker |
| `AIConversationId` local generation collides with existing UI expectations that the ID come from the server | Low | High | Audit every `AIConversationId` consumer in `driver.rs` before generating locally; confirm it is only used as a key for transcript storage and display |
| Diesel migration for `transcript_path` column breaks existing queries | Low | Low | Migration is additive (`ALTER TABLE … ADD COLUMN TEXT`); nullable column; existing `conversation_data` readers are unaffected (`schema.rs:11`) |

---

## Open questions

1. **`AIConversationId` consumer audit.** Which UI components display or depend on `AIConversationId`? Is it assumed to be a server-minted opaque string, or does it function as a pure local key? Read the consumers in `driver.rs` before generating locally.

2. **pi install surface.** Is pi distributed as `pi`, `omp`, or another binary name? What is the official install URL? The `cli_agent().command_prefix()` in `CLIAgent` drives `PATH` lookup and the validation error message. Determine before writing `PiHarness`.

3. **Gemini MCP.** Gemini's `build_runner` today takes `_resolved_mcp_servers` (ignored). Once the Drive MCP registry is established in [wave-3-mcp.md](wave-3-mcp.md), decide whether to add Gemini MCP propagation there or in a follow-on task; Gemini's config format must be discovered first.

4. **Block snapshot local path.** SPEC §5.8 keeps the `agent_conversations` table. Is `SerializedBlock` already written to SQLite elsewhere, or is the block snapshot a pure GCS artifact today? If the latter, `~/.drive/snapshots/` is the right local home; if the former, reuse the existing table.
