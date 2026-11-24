use std::collections::HashSet;
use std::fmt;
use std::sync::{Arc, Mutex};

use axum::{
    extract::{FromRequestParts, Request, State},
    http::{request::Parts, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Extension,
};
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use tower_sessions::Session;
use uuid::Uuid;

use lahak_core::extractors::TemplateUser;

use super::{
    backend::{AuthConfig, Credentials},
    errors::AuthError,
    models::{Permission, User},
};

/// The session key under which authentication data is stored.
const AUTH_SESSION_KEY: &str = "lahak.auth";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AuthData {
    /// Name of the backend that authenticated the user.
    backend: String,
    user_id: Uuid,
    /// Password hash at login time. Changing the password invalidates sessions.
    auth_hash: Vec<u8>,
}

/// The authentication state of the current request.
///
/// This is inserted into request extensions by [`load_auth_session`] and can
/// be used as an extractor in handlers.
#[derive(Clone)]
pub struct AuthSession {
    config: AuthConfig,
    session: Session,
    /// The authenticated user, if any.
    pub user: Option<User>,
    /// The backend selected by the most recent successful authentication.
    pending_backend: Option<String>,
    /// Union of permissions across backends, cached for this request.
    permissions: Arc<Mutex<Option<HashSet<Permission>>>>,
}

impl fmt::Debug for AuthSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthSession")
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

impl AuthSession {
    fn new(config: AuthConfig, session: Session, user: Option<User>) -> Self {
        Self {
            config,
            session,
            user,
            pending_backend: None,
            permissions: Arc::new(Mutex::new(None)),
        }
    }

    async fn from_stored(config: AuthConfig, session: Session) -> Result<Self, AuthError> {
        let data: Option<AuthData> = session.get(AUTH_SESSION_KEY).await?;
        let Some(data) = data else {
            return Ok(Self::new(config, session, None));
        };

        let Some(backend) = config.get(&data.backend) else {
            tracing::warn!(
                backend = %data.backend,
                "session references an unknown authentication backend; logging out"
            );
            session.flush().await?;
            return Ok(Self::new(config, session, None));
        };

        let user = match backend.get_user(data.user_id).await? {
            Some(user)
                if user.is_active && bool::from(data.auth_hash.ct_eq(user.session_auth_hash())) =>
            {
                Some(user)
            }
            Some(_) | None => {
                session.flush().await?;
                None
            }
        };

        Ok(Self::new(config, session, user))
    }

    /// Attempts to authenticate the given credentials against each configured
    /// backend, in order.
    ///
    /// A successful authentication does not log the user in by itself; call
    /// [`login`](Self::login) afterwards. The backend that accepted the
    /// credentials is remembered for [`login`](Self::login).
    pub async fn authenticate(
        &mut self,
        credentials: impl Into<Credentials>,
    ) -> Result<Option<User>, AuthError> {
        let credentials = credentials.into();
        self.pending_backend = None;

        for backend in self.config.backends() {
            if let Some(user) = backend.authenticate(&credentials).await? {
                self.pending_backend = Some(backend.name().to_owned());
                return Ok(Some(user));
            }
        }

        Ok(None)
    }

    /// Logs in the user with the backend that authenticated them.
    ///
    /// Call [`authenticate`](Self::authenticate) first, or use
    /// [`login_with`](Self::login_with) when the flow has already resolved a
    /// backend name.
    pub async fn login(&mut self, user: &User) -> Result<(), AuthError> {
        let backend = self
            .pending_backend
            .clone()
            .ok_or(AuthError::NoBackendSelected)?;

        self.login_with(&backend, user).await
    }

    /// Logs in the user with an explicitly named backend.
    ///
    /// This is useful for flows that do not go through
    /// [`authenticate`](Self::authenticate), such as an OIDC callback that
    /// resolves an external identity to a local user.
    pub async fn login_with(&mut self, backend: &str, user: &User) -> Result<(), AuthError> {
        let backend_impl = self
            .config
            .get(backend)
            .ok_or_else(|| AuthError::UnknownBackend(backend.to_owned()))?
            .clone();

        // Cycle the session ID before storing the authenticated state to
        // mitigate session fixation.
        if self.user.is_none() {
            self.session.cycle_id().await?;
        }

        let data = AuthData {
            backend: backend.to_owned(),
            user_id: user.id,
            auth_hash: user.session_auth_hash().to_vec(),
        };
        self.session.insert(AUTH_SESSION_KEY, data).await?;

        // Recording the login is metadata only; a failure must not prevent an
        // otherwise successful login.
        if let Err(error) = backend_impl.record_login(user).await {
            tracing::warn!(%error, "failed to record login");
        }

        self.user = Some(user.clone());
        self.pending_backend = None;
        self.clear_permissions_cache();
        Ok(())
    }

    /// Logs the current user out and flushes the session.
    pub async fn logout(&mut self) -> Result<Option<User>, AuthError> {
        self.session.flush().await?;
        self.pending_backend = None;
        self.clear_permissions_cache();
        Ok(self.user.take())
    }

    /// Returns all permissions granted to the current user by the configured
    /// backends.
    ///
    /// The union is cached for the lifetime of the request.
    pub async fn all_permissions(&self) -> Result<HashSet<Permission>, AuthError> {
        if let Some(permissions) = self.cached_permissions() {
            return Ok(permissions);
        }

        let Some(user) = self.user.as_ref() else {
            return Ok(HashSet::new());
        };

        let mut permissions = HashSet::new();
        for backend in self.config.backends() {
            permissions.extend(backend.get_all_permissions(user).await?);
        }

        *self.permissions.lock().unwrap() = Some(permissions.clone());
        Ok(permissions)
    }

    /// Returns whether the current user has the given permission.
    ///
    /// Superusers always have every permission. Backends are consulted in
    /// order and the first grant wins.
    pub async fn has_perm(&self, permission: &Permission) -> Result<bool, AuthError> {
        let Some(user) = self.user.as_ref() else {
            return Ok(false);
        };

        if user.is_superuser {
            return Ok(true);
        }

        if let Some(permissions) = self.cached_permissions() {
            return Ok(permissions.contains(permission));
        }

        for backend in self.config.backends() {
            if backend.has_perm(user, permission).await? {
                return Ok(true);
            }
        }

        Ok(false)
    }

    /// Returns whether the current user has any permission for the given model.
    pub async fn has_any_model_perm(&self, model_name: &str) -> Result<bool, AuthError> {
        let Some(user) = self.user.as_ref() else {
            return Ok(false);
        };

        if user.is_superuser {
            return Ok(true);
        }

        let underscore_prefix = format!("{model_name}_");
        let dot_prefix = format!("{model_name}.");
        Ok(self.all_permissions().await?.iter().any(|permission| {
            permission.name.starts_with(&underscore_prefix)
                || permission.name.starts_with(&dot_prefix)
        }))
    }

    fn cached_permissions(&self) -> Option<HashSet<Permission>> {
        self.permissions.lock().unwrap().clone()
    }

    fn clear_permissions_cache(&self) {
        *self.permissions.lock().unwrap() = None;
    }
}

impl<S> FromRequestParts<S> for AuthSession
where
    S: Send + Sync,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<AuthSession>()
            .cloned()
            .ok_or(StatusCode::INTERNAL_SERVER_ERROR)
    }
}

/// Loads the authentication state from the session and inserts it into the
/// request extensions.
///
/// Use this with [`axum::middleware::from_fn_with_state`], passing an
/// [`AuthConfig`] as the middleware state.
pub async fn load_auth_session(
    State(config): State<AuthConfig>,
    Extension(session): Extension<Session>,
    mut request: Request,
    next: Next,
) -> Response {
    let login_limiter = config.login_limiter();
    let auth_session = match AuthSession::from_stored(config, session).await {
        Ok(session) => session,
        Err(error) => {
            tracing::error!(%error, "failed to load authentication session");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    let template_user = auth_session.user.as_ref().map(|user| TemplateUser {
        username: user.username.clone(),
        email: user.email.clone(),
    });

    request.extensions_mut().insert(auth_session);
    request.extensions_mut().insert(template_user);
    request.extensions_mut().insert(login_limiter);

    next.run(request).await
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use time::OffsetDateTime;
    use tower_sessions::MemoryStore;

    use super::*;
    use crate::backend::AuthBackend;

    struct TestBackend {
        name: &'static str,
        accepts_credentials: bool,
        user: Option<User>,
        permissions: HashSet<Permission>,
    }

    impl TestBackend {
        fn new(name: &'static str, user: Option<User>) -> Self {
            Self {
                name,
                accepts_credentials: user.is_some(),
                user,
                permissions: HashSet::new(),
            }
        }

        fn with_permissions(mut self, permissions: &[&str]) -> Self {
            self.permissions = permissions
                .iter()
                .map(|permission| Permission::from(*permission))
                .collect();
            self
        }
    }

    #[async_trait]
    impl AuthBackend for TestBackend {
        fn name(&self) -> &str {
            self.name
        }

        async fn authenticate(
            &self,
            _credentials: &Credentials,
        ) -> Result<Option<User>, AuthError> {
            Ok(self
                .accepts_credentials
                .then(|| self.user.clone())
                .flatten())
        }

        async fn get_user(&self, _user_id: Uuid) -> Result<Option<User>, AuthError> {
            Ok(self.user.clone())
        }

        async fn get_all_permissions(
            &self,
            _user: &User,
        ) -> Result<HashSet<Permission>, AuthError> {
            Ok(self.permissions.clone())
        }
    }

    fn test_user() -> User {
        User {
            id: Uuid::new_v4(),
            email: "test@example.com".to_owned(),
            username: "test".to_owned(),
            first_name: "Test".to_owned(),
            last_name: "User".to_owned(),
            password_hash: "password-hash".to_owned(),
            is_admin: false,
            is_superuser: false,
            is_active: true,
            is_email_confirmed: true,
            properties: serde_json::json!({}),
            last_login: None,
            created_at: OffsetDateTime::now_utc(),
            updated_at: OffsetDateTime::now_utc(),
        }
    }

    fn test_session() -> Session {
        Session::new(None, Arc::new(MemoryStore::default()), None)
    }

    #[tokio::test]
    async fn authenticate_tries_backends_in_order_and_records_the_match() {
        let user = test_user();
        let config = AuthConfig::new(vec![
            Arc::new(TestBackend::new("first", None)),
            Arc::new(TestBackend::new("second", Some(user.clone()))),
        ]);
        let session = test_session();
        let mut auth_session = AuthSession::new(config, session.clone(), None);

        let authenticated = auth_session
            .authenticate(Credentials::new("test", "secret"))
            .await
            .unwrap()
            .expect("second backend should authenticate the user");
        assert_eq!(authenticated.id, user.id);

        auth_session.login(&authenticated).await.unwrap();

        let stored: AuthData = session
            .get(AUTH_SESSION_KEY)
            .await
            .unwrap()
            .expect("login should store auth data");
        assert_eq!(stored.backend, "second");
        assert_eq!(stored.user_id, user.id);
        assert_eq!(stored.auth_hash, user.session_auth_hash());
    }

    #[tokio::test]
    async fn login_without_authenticating_first_fails() {
        let user = test_user();
        let config = AuthConfig::single(Arc::new(TestBackend::new("test", Some(user.clone()))));
        let mut auth_session = AuthSession::new(config, test_session(), None);

        let error = auth_session.login(&user).await.unwrap_err();
        assert!(matches!(error, AuthError::NoBackendSelected));
    }

    #[tokio::test]
    async fn login_with_an_unknown_backend_fails() {
        let user = test_user();
        let config = AuthConfig::single(Arc::new(TestBackend::new("test", Some(user.clone()))));
        let mut auth_session = AuthSession::new(config, test_session(), None);

        let error = auth_session.login_with("missing", &user).await.unwrap_err();
        assert!(matches!(error, AuthError::UnknownBackend(name) if name == "missing"));
    }

    #[tokio::test]
    async fn backends_that_only_authenticate_grant_no_permissions() {
        let user = test_user();
        let config = AuthConfig::single(Arc::new(TestBackend::new("test", Some(user.clone()))));
        let auth_session = AuthSession::new(config, test_session(), Some(user));

        assert!(!auth_session
            .has_perm(&Permission::from("user_view"))
            .await
            .unwrap());
        assert!(auth_session.all_permissions().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn permissions_are_unioned_across_backends() {
        let user = test_user();
        let config = AuthConfig::new(vec![
            Arc::new(
                TestBackend::new("database", Some(user.clone()))
                    .with_permissions(&["user_view", "user_change"]),
            ),
            Arc::new(
                TestBackend::new("external", Some(user.clone())).with_permissions(&["group_view"]),
            ),
        ]);
        let auth_session = AuthSession::new(config, test_session(), Some(user));

        let permissions = auth_session.all_permissions().await.unwrap();
        assert_eq!(permissions.len(), 3);
        assert!(permissions.contains(&Permission::from("group_view")));
        assert!(auth_session
            .has_perm(&Permission::from("user_change"))
            .await
            .unwrap());
        assert!(!auth_session
            .has_perm(&Permission::from("user_delete"))
            .await
            .unwrap());
    }

    #[tokio::test]
    async fn model_permission_prefix_requires_a_boundary() {
        let user = test_user();
        let config = AuthConfig::single(Arc::new(
            TestBackend::new("test", Some(user.clone())).with_permissions(&[
                "user_view",
                "user_export",
                "audit.read",
            ]),
        ));
        let auth_session = AuthSession::new(config, test_session(), Some(user));

        assert!(auth_session.has_any_model_perm("user").await.unwrap());
        assert!(!auth_session.has_any_model_perm("use").await.unwrap());
        assert!(!auth_session.has_any_model_perm("users").await.unwrap());
        assert!(auth_session.has_any_model_perm("audit").await.unwrap());
        assert!(!auth_session.has_any_model_perm("audi").await.unwrap());
    }

    #[tokio::test]
    async fn superusers_have_every_permission() {
        let mut user = test_user();
        user.is_superuser = true;
        let config = AuthConfig::single(Arc::new(TestBackend::new("test", Some(user.clone()))));
        let auth_session = AuthSession::new(config, test_session(), Some(user));

        assert!(auth_session
            .has_perm(&Permission::from("anything"))
            .await
            .unwrap());
        assert!(auth_session.has_any_model_perm("anything").await.unwrap());
    }

    #[tokio::test]
    async fn changing_the_password_invalidates_the_session() {
        let user = test_user();
        let config = AuthConfig::single(Arc::new(TestBackend::new("test", Some(user.clone()))));
        let session = test_session();
        session
            .insert(
                AUTH_SESSION_KEY,
                AuthData {
                    backend: "test".to_owned(),
                    user_id: user.id,
                    auth_hash: b"old-password-hash".to_vec(),
                },
            )
            .await
            .unwrap();

        let auth_session = AuthSession::from_stored(config, session.clone())
            .await
            .unwrap();
        assert!(auth_session.user.is_none());
        assert!(session
            .get::<AuthData>(AUTH_SESSION_KEY)
            .await
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn inactive_users_are_logged_out() {
        let mut user = test_user();
        user.is_active = false;
        let config = AuthConfig::single(Arc::new(TestBackend::new("test", Some(user.clone()))));
        let session = test_session();
        session
            .insert(
                AUTH_SESSION_KEY,
                AuthData {
                    backend: "test".to_owned(),
                    user_id: user.id,
                    auth_hash: user.session_auth_hash().to_vec(),
                },
            )
            .await
            .unwrap();

        let auth_session = AuthSession::from_stored(config, session.clone())
            .await
            .unwrap();
        assert!(auth_session.user.is_none());
        assert!(session
            .get::<AuthData>(AUTH_SESSION_KEY)
            .await
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn sessions_referencing_removed_backends_are_logged_out() {
        let user = test_user();
        let config = AuthConfig::single(Arc::new(TestBackend::new("test", Some(user.clone()))));
        let session = test_session();
        session
            .insert(
                AUTH_SESSION_KEY,
                AuthData {
                    backend: "removed".to_owned(),
                    user_id: user.id,
                    auth_hash: user.session_auth_hash().to_vec(),
                },
            )
            .await
            .unwrap();

        let auth_session = AuthSession::from_stored(config, session.clone())
            .await
            .unwrap();
        assert!(auth_session.user.is_none());
        assert!(session
            .get::<AuthData>(AUTH_SESSION_KEY)
            .await
            .unwrap()
            .is_none());
    }
}
