# ADR-0004: Remove auth; run as a permanent local user

- **Status:** Accepted
- **Date:** 2026-06-08
- **Deciders:** project author

## Context

Drive has no accounts. Warp's terminal already runs logged-out, but its AI is gated behind a non-anonymous account, and all server traffic is Firebase-authed. We remove sign-in entirely while keeping the AI usable.

## Technical context

From `architecture-map.md` §7 (auth map):

- First-launch gate: `app/src/root_view.rs:1664-1699`; the `SkipFirebaseAnonymousUser` path (`:1691`) already drops straight into the terminal logged-out.
- AI gate: `app/src/settings/ai.rs:1547-1555` checks `!is_anonymous_or_logged_out` — blocks AI for logged-out users, even with BYO keys.
- `AuthState` / `AuthStateProvider` (`crates/warp_server_auth`) is read at ~50 sites; `AuthState::initialize` is at `.../auth_state.rs:120`. There is no existing "local user" type.

## Decision drivers

- No account, no Firebase; AI must work without login.
- Minimize churn across ~50 `is_*`/`current_user` call sites.

## Considered options

1. **Stub `AuthState` to a permanent local `User` + drop the AI gate** — keep the type as a thin local shim.
2. **Delete the `AuthState` type entirely** — touches ~50 sites plus cascading types; high churn.
3. **Feature-flag bypass only** — fragile; leaves the cloud auth machinery resident.

## Decision

We will **stub `AuthState::initialize` to return a permanent local `User`** (`is_onboarded = true`, non-anonymous, local credentials) and **remove the `!is_anonymous_or_logged_out` AI gate** in `settings/ai.rs`. We keep `AuthState` as a thin local shim so the ~50 read sites compile unchanged, and remove the `firebase` / `warp_server_auth` network paths. `managed_secrets`' `ActorProvider` is no-op'd.

## Consequences

- **Positive:** zero-account operation; minimal call-site churn; AI unblocked offline.
- **Negative / cost:** `AuthState` lingers as a mostly-inert shim (some dead fields).
- **Neutral / follow-ups:** revisit deleting the shim once the call sites are naturally refactored.

## References

- `architecture-map.md` §7.
- Source: `app/src/root_view.rs:1664-1699`; `app/src/settings/ai.rs:1547-1555`; `crates/warp_server_auth/.../auth_state.rs:120`.
- Related: ADR-0003 (AI transport), ADR-0002 (egress).
