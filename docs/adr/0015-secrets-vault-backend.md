# ADR-0015: Secrets vault backend — OS keychain via `warpui_extras::secure_storage`

- **Status:** Accepted (Linux/Windows fallback audit deferred — see grill note)
- **Date:** 2026-06-09
- **Deciders:** project author

## Context

Drive's Wave 2.5 track must remove the `managed_secrets` / `managed_secrets_wasm` crates and their GCP-federated secret-resolution path, which reaches `iamcredentials.googleapis.com` in violation of ADR-0002. The API-key surface that replaces it — `ApiKeyManager` — must persist provider keys across restarts in a durable, encrypted store that the user controls.

## Technical context

`ApiKeyManager` (`crates/ai/src/api_keys.rs:5-9, 349-394`) is the in-app key surface for BYOK. It already calls `warpui_extras::secure_storage` (the OS keychain on macOS; `keyring`-equivalent via the `warpui_extras` abstraction) for both reads (`load_keys_from_secure_storage`, line 349) and writes (`write_keys_to_secure_storage`, line 369). The key is serialized to JSON and stored under `"AiApiKeys"` (`api_keys.rs:9`). The `write` defers the keychain call off the event-processing path via a `ctx.spawn` callback (`api_keys.rs:386`) to avoid blocking the UI.

The `ManagedSecretManager` in `crates/managed_secrets/src/manager.rs:30-40` is constructed at `app/src/lib.rs:1352-1353` with `server_api_provider.as_ref(ctx).get_managed_secrets_client()`. Removing `ManagedSecretManager` also removes its `ActorProvider` dependency (`manager.rs:26-28`), which exists only to surface the GCP workload-identity actor UID — meaningless without GCP federation.

The three alternative backends considered were:
- **OS keychain via `warpui_extras::secure_storage`** — already implemented by `ApiKeyManager`.
- **Encrypted SQLite blob** — would require a new crate (e.g. `sqlcipher`), a key-derivation step (system entropy or passphrase), and migration logic; adds ~2 k LOC for parity with what already works.
- **age-encrypted file** — requires bundling `age` (additional dep), managing the file path, and a separate key material story; no advantage over the keychain on macOS.

## Decision drivers

- ADR-0002: zero egress — `iamcredentials.googleapis.com` must be cut.
- KISS / YAGNI: prefer extending existing code over introducing new infrastructure.
- Verifiability: the audit test at `execute_inner` (`crates/http_client/src/lib.rs:356`) must stay green; a pure in-process keychain call introduces no new egress surface.
- No new crates: adding `sqlcipher` or `age` adds build complexity and dependency surface.

## Considered options

1. **OS keychain via `warpui_extras::secure_storage` (current `ApiKeyManager` impl)** — already coded, no new deps, platform-native encryption on macOS. Fast-follow: Linux uses the same `warpui_extras` abstraction (Secret Service / file fallback).
2. **Encrypted SQLite blob** — portable, but adds a new crate, key-derivation story, and ~2 k LOC for a problem already solved.
3. **age-encrypted file** — human-friendly for power users, but requires key management and adds a build dep; no advantage in a GUI app with a keychain.

## Decision

**We will keep `warpui_extras::secure_storage` (OS keychain) as the secrets vault backend, exactly as `ApiKeyManager` already uses it.** No new crates or backend swap is needed. The Wave 2.5 work is entirely removal:

1. Delete the `managed_secrets` and `managed_secrets_wasm` crates from the workspace.
2. Remove or stub the call sites enumerated in §5.6 of `SPEC.md` (see inventory).
3. No-op `ActorProvider` is eliminated along with `ManagedSecretManager` — there is no remaining call site that requires it.
4. `ApiKeyManager::new` at `app/src/lib.rs:1336` is kept as-is; its `secure_storage` backend is unchanged.

The "backend replacement" framing in earlier drafts of `SPEC.md §5.6` was incorrect: the keychain backend was already in place. The actual work is removing the GCP-federated layer on top of it.

> **Grill note (resolved 2026-06-09 — deferred):** the `warpui_extras::secure_storage` abstraction's Linux and Windows fallback behavior (Secret Service unavailable; headless environments) has not been audited. Decision: **deferred** — Linux support is out of current scope (macOS-only per ADR-0007's "Linux fast-follow" not yet scheduled). The audit becomes a precondition of whichever wave picks up the Linux target, not of Wave 2.5.

## Consequences

- **Positive:** zero new dependencies; `ApiKeyManager` read/write paths are unchanged; the GCP egress surface is eliminated entirely; audit test stays clean.
- **Negative / cost:** on Linux without a Secret Service daemon (e.g. headless CI), `warpui_extras::secure_storage` may fall back to an unencrypted file; this needs a follow-up audit for non-macOS targets (ADR-0007 fast-follow).
- **Neutral / follow-ups:** the `ActorProvider` trait and `ManagedSecretManager::new` constructor are dead once the crate is removed — no stub needed, just delete.

## References

- `crates/ai/src/api_keys.rs:5-9, 349-394` — `ApiKeyManager` secure-storage implementation.
- `crates/managed_secrets/src/manager.rs:26-40` — `ActorProvider` trait and `ManagedSecretManager::new`.
- `app/src/lib.rs:1336, 1352-1353` — `ApiKeyManager::new` and `ManagedSecretManager::new` init sites.
- `architecture-map.md` §5 — egress map; `iamcredentials.googleapis.com` listed as a GCP on-demand emitter.
- ADR-0002 (zero-egress invariant), ADR-0004 (remove auth; `ActorProvider` no-op call), ADR-0007 (macOS/Metal first; Linux fast-follow).
- `SPEC.md §5.6` — secrets vault track; §11 item 1 (resolved by this ADR).
