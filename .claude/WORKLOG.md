# WORKLOG — wave1/1.2-auth-local

## 2026-06-09

### Task start (round 1)
Implement ADR-0004: stub AuthState to permanent local user; drop AI account-gate; remove firebase auth paths.

### Scope
- `crates/warp_server_auth/src/auth_state.rs` — stub `initialize()` to return permanent local `User`
- `crates/warp_server_auth/src/credentials.rs` — add `Credentials::Local` variant
- `crates/warp_server_auth/src/user_uid.rs` — add `LOCAL_USER_UID` / `LOCAL_USER_EMAIL` constants
- `app/src/settings/ai.rs:1547-1555` — remove `!is_anonymous_or_logged_out` AI gate
- Tests added in `crates/warp_server_auth/src/auth_state.rs` (mod tests)

### Decisions
- Keep `AuthState` struct unchanged (all ~50 read sites compile without modification)
- Add `Credentials::Local` so `is_logged_in()` returns true (credentials present), meaning `is_anonymous_or_logged_out()` returns false
- `LOCAL_USER` is `is_onboarded=true`, `anonymous_user_type=None`, `is_on_work_domain=false` (conservative defaults)
- `initialize()` always returns local user — drops firebase/API-key/env-var paths entirely on Drive builds
- AI gate removal in `app/src/settings/ai.rs` is a 3-line change (warpui-coupled, implemented but build deferred)

---

## 2026-06-09 — Round 2 fix-up (all 9 defects + 3 improvements addressed)

### Defects fixed

1. **Cargo.toml** — removed `warp_graphql`, `warp_managed_secrets`, `cynic` from deps
2. **user.rs** — removed `warp_graphql` imports (FirebaseProfile, ServerTimestamp), removed 5 From/TryFrom impls; dropped `pub mod persistence`; defined local `ServerTimestamp` newtype; added `User::local()` public constructor
3. **auth_state.rs** — deleted `warp_managed_secrets::ActorProvider` impl; deleted `apply_persisted_user()`, `update_firebase_tokens()`, `set_remote_server_bearer_token()`, `apply_remote_server_auth_context()`, `set_remote_server_user()`; made `initialize()` unconditional (no `should_use_test_user` branch); removed `local_user()` private helper (superseded by `User::local()`); removed all warp_graphql/Channel/ChannelState/LOCAL_USER_EMAIL/API_KEY_PREFIX unused imports
4. **credentials.rs** — defined local `OwnerType` enum (no longer from warp_graphql); fixed `is_externally_managed()` for `Local` → `true`; removed module-level prose doc block
5. **user_uid.rs** — removed `From<UserUid> for cynic::Id` impl
6. **user/persistence.rs + user/persistence_tests.rs** — deleted entirely
7. **app/src/auth/auth_manager.rs** — removed `PersistedUser` import; collapsed `PersistAction::Persist` arm to no-op (Drive has no keychain write)
8. **ai.rs** — removed the `!is_anonymous_or_logged_out` gate (already done round 1, reconfirmed)

### Improvements addressed

- Trimmed module-level prose blocks from credentials.rs and auth_state.rs to comply with comment-style rule
- `LOCAL_USER_EMAIL` compile-time-style test added in user_tests.rs (contains '@' and '.')
- `User::local()` is now a public constructor on `User`, not a private helper on `AuthState`

### Test result
`cargo test -p warp_server_auth` — 11 tests pass, 0 failures
