use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{DateTime, Duration, Utc};
use parking_lot::RwLock;
use uuid::Uuid;
use warpui_core::{AppContext, Entity, SingletonEntity};

use super::anonymous_id::get_or_create_anonymous_id;
use super::credentials::{Credentials, OwnerType};
use super::user::{AnonymousUserType, PersonalObjectLimits, PrincipalType, User};
use super::UserUid;

const ANONYMOUS_USER_NOTIFICATION_BLOCK_TIMER: Duration = Duration::days(7);

/// AuthState holds information about the currently-logged in user.
pub struct AuthState {
    user: RwLock<Option<User>>,
    anonymous_id: Uuid,
    needs_reauth: AtomicBool,
    credentials: RwLock<Option<Credentials>>,
}

impl AuthState {
    fn new(ctx: &AppContext) -> Self {
        Self {
            user: RwLock::new(None),
            anonymous_id: get_or_create_anonymous_id(ctx),
            needs_reauth: AtomicBool::new(false),
            credentials: RwLock::new(None),
        }
    }

    #[cfg(any(
        test,
        feature = "integration_tests",
        feature = "skip_login",
        feature = "test-util"
    ))]
    fn test_credentials() -> Credentials {
        #[cfg(any(test, feature = "integration_tests", feature = "skip_login"))]
        {
            Credentials::Test
        }
        #[cfg(all(
            feature = "test-util",
            not(any(test, feature = "integration_tests", feature = "skip_login"))
        ))]
        {
            Credentials::SessionCookie
        }
    }

    #[cfg(any(test, feature = "integration_tests", feature = "test-util"))]
    pub fn new_for_test() -> Self {
        Self {
            user: RwLock::new(Some(User::test())),
            anonymous_id: Uuid::new_v4(),
            needs_reauth: AtomicBool::new(false),
            credentials: RwLock::new(Some(Self::test_credentials())),
        }
    }

    #[cfg(any(test, feature = "test-util"))]
    pub fn new_logged_out_for_test() -> Self {
        Self {
            user: RwLock::new(None),
            anonymous_id: Uuid::new_v4(),
            needs_reauth: AtomicBool::new(false),
            credentials: RwLock::new(None),
        }
    }

    #[cfg(any(test, feature = "test-util"))]
    pub fn new_anonymous_for_test() -> Self {
        use super::user::AnonymousUserType;
        Self {
            user: RwLock::new(Some(User {
                anonymous_user_type: Some(AnonymousUserType::NativeClientAnonymousUserFeatureGated),
                ..User::test()
            })),
            anonymous_id: Uuid::new_v4(),
            needs_reauth: AtomicBool::new(false),
            credentials: RwLock::new(Some(Self::test_credentials())),
        }
    }

    /// Initialises auth state as a permanent local user (Drive — no account required).
    ///
    /// The original Firebase/API-key/secure-storage path is removed per ADR-0004.
    /// Test builds use `new_for_test()` — this path is production-only.
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    pub fn initialize(ctx: &AppContext, _api_key: Option<String>) -> Self {
        let state = Self::new(ctx);
        state.set_user(Some(User::local()));
        state.set_credentials(Some(Credentials::Local));
        state
    }

    /// Determines the appropriate persistence action based on the current auth state.
    pub fn persist_action(&self) -> PersistAction {
        let user = self.user.read().clone();
        let credentials = self.credentials.read().clone();

        match (user, credentials) {
            // Remove persisted auth state if it is unset in-memory.
            (None, None) => PersistAction::Remove,
            (Some(_), Some(Credentials::ApiKey { .. })) => PersistAction::DoNothing,
            (Some(_), Some(Credentials::Bearer(_))) => PersistAction::DoNothing,
            (Some(_), Some(Credentials::SessionCookie)) => PersistAction::DoNothing,
            (Some(_), Some(Credentials::Local)) => PersistAction::DoNothing,
            #[cfg(any(test, feature = "integration_tests", feature = "skip_login"))]
            (Some(_), Some(Credentials::Test)) => PersistAction::DoNothing,
            // Firebase credentials are no longer written; treat as do-nothing in Drive.
            (Some(_), Some(Credentials::Firebase(_))) => PersistAction::DoNothing,
            // Transient states during initialization or refresh.
            (None, Some(_)) | (Some(_), None) => PersistAction::DoNothing,
        }
    }

    pub fn set_user(&self, user: Option<User>) {
        *self.user.write() = user;
    }

    pub fn credentials(&self) -> Option<Credentials> {
        self.credentials.read().clone()
    }

    pub fn set_credentials(&self, credentials: Option<Credentials>) {
        *self.credentials.write() = credentials;
    }

    pub fn is_logged_in(&self) -> bool {
        self.credentials.read().is_some()
    }

    /// Returns whether the user should be treated as not having a full account.
    ///
    /// Uses `unwrap_or(true)` so that during transient init (credentials present, user not yet
    /// loaded) the caller is conservatively treated as lacking a full account.
    pub fn is_anonymous_or_logged_out(&self) -> bool {
        !self.is_logged_in() || self.is_user_anonymous().unwrap_or(true)
    }

    pub fn get_access_token_ignoring_validity(&self) -> Option<String> {
        let credentials = self.credentials.read();
        credentials.as_ref()?.bearer_token().bearer_token()
    }

    pub fn username_for_display(&self) -> Option<String> {
        Some(self.user.read().as_ref()?.username_for_display().to_owned())
    }

    pub fn display_name(&self) -> Option<String> {
        self.user
            .read()
            .as_ref()
            .and_then(|user| user.display_name().to_owned())
    }

    pub fn user_email(&self) -> Option<String> {
        self.user
            .read()
            .as_ref()
            .map(|user| user.metadata.email.clone())
    }

    pub fn is_onboarded(&self) -> Option<bool> {
        self.user.read().as_ref().map(|user| user.is_onboarded)
    }

    pub fn user_email_domain(&self) -> Option<String> {
        self.user.read().as_ref().map(|user| {
            user.metadata
                .email
                .clone()
                .split('@')
                .nth(1)
                .unwrap_or("")
                .to_string()
        })
    }

    pub fn is_user_anonymous(&self) -> Option<bool> {
        self.user
            .read()
            .as_ref()
            .map(|user| user.is_user_anonymous())
    }

    pub fn is_user_web_anonymous_user(&self) -> Option<bool> {
        self.user.read().as_ref().map(|user| {
            user.anonymous_user_type() == Some(AnonymousUserType::WebClientAnonymousUser)
                && user.linked_at().is_none()
        })
    }

    pub fn is_anonymous_user_feature_gated(&self) -> Option<bool> {
        self.user.read().as_ref().map(|user| {
            if !self.is_user_anonymous().unwrap_or_default() {
                return false;
            }

            matches!(
                user.anonymous_user_type(),
                Some(AnonymousUserType::NativeClientAnonymousUserFeatureGated)
            )
        })
    }

    pub fn user_photo_url(&self) -> Option<String> {
        self.user
            .read()
            .as_ref()
            .and_then(|user| user.metadata.photo_url.clone())
    }

    pub fn needs_sso_link(&self) -> Option<bool> {
        self.user.read().as_ref().map(|user| user.needs_sso_link)
    }

    pub fn anonymous_user_type(&self) -> Option<AnonymousUserType> {
        self.user
            .read()
            .as_ref()
            .and_then(|user| user.anonymous_user_type())
    }

    pub fn personal_object_limits(&self) -> Option<PersonalObjectLimits> {
        self.user
            .read()
            .as_ref()
            .and_then(|user| user.personal_object_limits())
    }

    pub fn set_is_onboarded(&self, is_onboarded: bool) {
        if let Some(user) = self.user.write().as_mut() {
            user.is_onboarded = is_onboarded;
        }
    }

    pub fn user_id(&self) -> Option<UserUid> {
        self.user.read().as_ref().map(|user| user.local_id)
    }

    pub fn anonymous_id(&self) -> String {
        self.anonymous_id.to_string()
    }

    pub fn needs_reauth(&self) -> bool {
        self.needs_reauth.load(Ordering::Relaxed)
    }

    pub fn set_needs_reauth(&self, new_needs_reauth: bool) -> bool {
        let prev_needs_reauth = self.needs_reauth.swap(new_needs_reauth, Ordering::Relaxed);
        !prev_needs_reauth && new_needs_reauth
    }

    pub fn anonymous_user_renotification_block_expired(
        &self,
        last_time_opt: Option<String>,
    ) -> bool {
        self.is_anonymous_user_feature_gated().unwrap_or_default()
            && last_time_opt
                .and_then(|last_time_string| last_time_string.parse::<DateTime<Utc>>().ok())
                .is_none_or(|last_time| {
                    Utc::now() - ANONYMOUS_USER_NOTIFICATION_BLOCK_TIMER >= last_time
                })
    }

    pub fn is_on_work_domain(&self) -> Option<bool> {
        self.user.read().as_ref().map(|user| user.is_on_work_domain)
    }

    pub fn is_api_key_authenticated(&self) -> bool {
        matches!(
            self.credentials.read().as_ref(),
            Some(Credentials::ApiKey { .. })
        )
    }

    pub fn api_key(&self) -> Option<String> {
        let credentials = self.credentials.read();
        credentials.as_ref()?.as_api_key().map(|s| s.to_owned())
    }

    pub fn principal_type(&self) -> Option<PrincipalType> {
        self.user.read().as_ref().map(|user| user.principal_type)
    }

    pub fn is_service_account(&self) -> bool {
        matches!(self.principal_type(), Some(PrincipalType::ServiceAccount))
    }

    pub fn global_skills(&self) -> Vec<String> {
        self.user
            .read()
            .as_ref()
            .map(|user| user.global_skills.clone())
            .unwrap_or_default()
    }

    pub fn api_key_owner_type(&self) -> Option<OwnerType> {
        self.credentials.read().as_ref()?.api_key_owner_type()
    }

    /// Stub — remote server is not supported in Drive (SPEC §1.2).
    pub fn set_remote_server_bearer_token(&self, _token: String) {}

    /// Stub — remote server is not supported in Drive (SPEC §1.2).
    pub fn apply_remote_server_auth_context(
        &self,
        _token: Option<String>,
        _user_id: Option<String>,
        _user_email: Option<String>,
    ) {
    }
}

/// AuthStateProvider is a singleton model which provides a reference to the global AuthState.
pub struct AuthStateProvider {
    auth_state: Arc<AuthState>,
}

impl AuthStateProvider {
    pub fn new(auth_state: Arc<AuthState>) -> Self {
        Self { auth_state }
    }

    #[cfg(any(test, feature = "test-util"))]
    pub fn new_for_test() -> Self {
        Self {
            auth_state: Arc::new(AuthState::new_for_test()),
        }
    }

    #[cfg(any(test, feature = "test-util"))]
    pub fn new_logged_out_for_test() -> Self {
        Self {
            auth_state: Arc::new(AuthState::new_logged_out_for_test()),
        }
    }

    #[cfg(any(test, feature = "test-util"))]
    pub fn new_anonymous_for_test() -> Self {
        Self {
            auth_state: Arc::new(AuthState::new_anonymous_for_test()),
        }
    }

    pub fn get(&self) -> &Arc<AuthState> {
        &self.auth_state
    }
}

impl Entity for AuthStateProvider {
    type Event = ();
}

impl SingletonEntity for AuthStateProvider {}

/// Describes what persistence action to take based on the current auth state.
pub enum PersistAction {
    /// Remove persisted credentials from secure storage (logged out).
    Remove,
    /// No persistence action needed.
    DoNothing,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::user_uid::{LOCAL_USER_EMAIL, LOCAL_USER_UID};

    fn local_state() -> AuthState {
        AuthState {
            user: RwLock::new(Some(User::local())),
            anonymous_id: uuid::Uuid::new_v4(),
            needs_reauth: AtomicBool::new(false),
            credentials: RwLock::new(Some(Credentials::Local)),
        }
    }

    #[test]
    fn local_user_is_not_anonymous_or_logged_out() {
        let state = local_state();
        assert!(!state.is_anonymous_or_logged_out());
    }

    #[test]
    fn local_user_is_logged_in() {
        let state = local_state();
        assert!(state.is_logged_in());
    }

    #[test]
    fn local_user_is_onboarded() {
        let state = local_state();
        assert_eq!(state.is_onboarded(), Some(true));
    }

    #[test]
    fn local_user_uid_and_email() {
        let state = local_state();
        assert_eq!(state.user_id().unwrap().as_str(), LOCAL_USER_UID);
        assert_eq!(state.user_email().unwrap(), LOCAL_USER_EMAIL);
    }

    #[test]
    fn local_user_persist_action_is_do_nothing() {
        let state = local_state();
        assert!(matches!(state.persist_action(), PersistAction::DoNothing));
    }

    #[test]
    fn local_user_is_not_anonymous() {
        let state = local_state();
        assert_eq!(state.is_user_anonymous(), Some(false));
    }

    #[test]
    fn local_credentials_are_externally_managed() {
        assert!(Credentials::Local.is_externally_managed());
    }
}
