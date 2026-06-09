use std::fmt;

use serde::{Deserialize, Serialize};

use super::user::FirebaseAuthTokens;

/// Owner type for an API key; mirrors the upstream GraphQL enum without pulling warp_graphql.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OwnerType {
    Team,
    User,
}

impl fmt::Display for OwnerType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OwnerType::Team => write!(f, "Team"),
            OwnerType::User => write!(f, "Personal"),
        }
    }
}

/// Represents the different ways a user can authenticate with Warp.
#[derive(Clone, Debug)]
pub enum Credentials {
    /// Firebase authentication with ID token and refresh token.
    Firebase(FirebaseAuthTokens),
    /// API key for direct server authentication.
    ApiKey {
        key: String,
        /// The owner type for this API key. Only set after user info is fetched from the server.
        owner_type: Option<OwnerType>,
    },
    /// Request-scoped or externally managed bearer token.
    Bearer(String),
    /// Authentication derived from an ambient browser session cookie.
    SessionCookie,
    /// Test credentials used in unit tests, integration tests, and skip_login builds.
    #[cfg(any(test, feature = "integration_tests", feature = "skip_login"))]
    Test,
    /// Permanent local user — Drive runs without any network account.
    Local,
}

impl Credentials {
    pub fn as_firebase(&self) -> Option<&FirebaseAuthTokens> {
        match self {
            Credentials::Firebase(tokens) => Some(tokens),
            _ => None,
        }
    }

    pub fn as_api_key(&self) -> Option<&str> {
        match self {
            Credentials::ApiKey { key, .. } => Some(key),
            _ => None,
        }
    }

    pub fn api_key_owner_type(&self) -> Option<OwnerType> {
        match self {
            Credentials::ApiKey { owner_type, .. } => *owner_type,
            _ => None,
        }
    }

    pub fn refresh_token(&self) -> Option<&str> {
        match self {
            Credentials::Firebase(tokens) => Some(&tokens.refresh_token),
            _ => None,
        }
    }

    pub fn bearer_token(&self) -> AuthToken {
        match self {
            Credentials::Firebase(tokens) => AuthToken::Firebase(tokens.id_token.clone()),
            Credentials::ApiKey { key, .. } => AuthToken::ApiKey(key.clone()),
            Credentials::Bearer(token) => AuthToken::Bearer(token.clone()),
            Credentials::SessionCookie => AuthToken::NoAuth,
            Credentials::Local => AuthToken::NoAuth,
            #[cfg(any(test, feature = "integration_tests", feature = "skip_login"))]
            Credentials::Test => AuthToken::NoAuth,
        }
    }

    /// Returns true when credentials are externally managed (Drive local user is externally managed
    /// in the sense that no refresh/re-auth flow is needed — it persists unconditionally).
    pub fn is_externally_managed(&self) -> bool {
        match self {
            Credentials::Bearer(_) | Credentials::Local => true,
            Credentials::Firebase(_)
            | Credentials::ApiKey { .. }
            | Credentials::SessionCookie => false,
            #[cfg(any(test, feature = "integration_tests", feature = "skip_login"))]
            Credentials::Test => false,
        }
    }

    pub fn login_token(&self) -> Option<LoginToken> {
        match self {
            Credentials::Firebase(tokens) => Some(LoginToken::Firebase(FirebaseToken::Refresh(
                RefreshToken::new(&tokens.refresh_token),
            ))),
            Credentials::ApiKey { key, .. } => Some(LoginToken::ApiKey(key.clone())),
            Credentials::Bearer(_) => None,
            Credentials::SessionCookie => Some(LoginToken::SessionCookie),
            Credentials::Local => None,
            #[cfg(any(test, feature = "integration_tests", feature = "skip_login"))]
            Credentials::Test => None,
        }
    }
}

/// Represents different types of authentication tokens.
#[derive(Debug, Clone)]
pub enum AuthToken {
    Firebase(String),
    ApiKey(String),
    Bearer(String),
    #[cfg_attr(
        not(any(
            test,
            feature = "integration_tests",
            feature = "skip_login",
            feature = "test-util"
        )),
        allow(dead_code)
    )]
    NoAuth,
}

impl AuthToken {
    pub fn as_bearer_token(&self) -> Option<&str> {
        match self {
            AuthToken::Firebase(token) => Some(token),
            AuthToken::ApiKey(key) => Some(key),
            AuthToken::Bearer(token) => Some(token),
            AuthToken::NoAuth => None,
        }
    }

    pub fn bearer_token(&self) -> Option<String> {
        match self {
            AuthToken::Firebase(token) => Some(token.clone()),
            AuthToken::ApiKey(key) => Some(key.clone()),
            AuthToken::Bearer(token) => Some(token.clone()),
            AuthToken::NoAuth => None,
        }
    }
}

/// Long-lived credentials exchanged for user information.
#[derive(Debug)]
pub enum LoginToken {
    Firebase(FirebaseToken),
    ApiKey(String),
    SessionCookie,
}

#[derive(Debug)]
pub enum FirebaseToken {
    Refresh(RefreshToken),
    Custom(String),
}

impl FirebaseToken {
    pub fn access_token_url(&self, api_key: &str) -> String {
        match self {
            FirebaseToken::Refresh(_) => {
                format!("https://securetoken.googleapis.com/v1/token?key={api_key}")
            }
            FirebaseToken::Custom(_) => {
                format!(
                    "https://identitytoolkit.googleapis.com/v1/accounts:signInWithCustomToken?key={api_key}"
                )
            }
        }
    }

    pub fn access_token_request_body(&self) -> Vec<(&str, &str)> {
        match self {
            FirebaseToken::Refresh(refresh_token) => vec![
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token.get()),
            ],
            FirebaseToken::Custom(custom_token) => {
                vec![("returnSecureToken", "true"), ("token", custom_token)]
            }
        }
    }

    pub fn proxy_url(&self, server_root: &str, api_key: &str) -> String {
        match self {
            FirebaseToken::Refresh(_) => format!("{server_root}/proxy/token?key={api_key}"),
            FirebaseToken::Custom(_) => {
                format!("{server_root}/proxy/customToken?key={api_key}")
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct RefreshToken(String);

impl RefreshToken {
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into())
    }

    pub fn get(&self) -> &str {
        self.0.as_str()
    }
}
