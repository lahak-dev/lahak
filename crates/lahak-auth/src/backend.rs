use std::collections::HashSet;
use std::sync::{Arc, LazyLock};

use async_trait::async_trait;
use djangohashers::{check_password_tolerant, make_password};
use sqlx::PgPool;
use tracing::instrument;
use uuid::Uuid;

use super::{
    errors::AuthError,
    forms::LoginForm,
    models::{Permission, User},
    rate_limit::LoginRateLimiter,
};

/// Credentials passed to authentication backends.
///
/// Backends should treat unknown credentials as a non-match by returning
/// `Ok(None)` rather than an error, so the next configured backend can be
/// tried. Errors are reserved for backend failures such as an unavailable
/// database.
#[derive(Clone)]
pub struct Credentials {
    username: String,
    password: String,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("username", &self.username)
            .field("password", &"<redacted>")
            .finish()
    }
}

/// A dummy hash used for nonexistent users. It uses the same algorithm and
/// work factor as real passwords so login timing does not reveal whether a
/// username exists.
static DUMMY_PASSWORD_HASH: LazyLock<String> =
    LazyLock::new(|| make_password("lahak-dummy-password"));

impl Credentials {
    /// Creates username/password credentials.
    pub fn new(username: impl Into<String>, password: impl Into<String>) -> Self {
        Self {
            username: username.into(),
            password: password.into(),
        }
    }

    /// The submitted username.
    pub fn username(&self) -> &str {
        &self.username
    }

    /// The submitted password.
    pub fn password(&self) -> &str {
        &self.password
    }
}

impl From<LoginForm> for Credentials {
    fn from(form: LoginForm) -> Self {
        Self::new(form.username, form.password)
    }
}

impl From<&LoginForm> for Credentials {
    fn from(form: &LoginForm) -> Self {
        Self::new(form.username.clone(), form.password.clone())
    }
}

/// An ordered collection of authentication backends.
///
/// Backends are tried in order during authentication. The backend that
/// authenticates a user is recorded in the session and used to load the user
/// on subsequent requests.
#[derive(Clone)]
pub struct AuthConfig {
    backends: Arc<[Arc<dyn AuthBackend>]>,
    login_limiter: Arc<LoginRateLimiter>,
}

impl AuthConfig {
    /// Creates a configuration from the given backends.
    ///
    /// # Panics
    ///
    /// Panics if two backends have the same [`AuthBackend::name`]. Names are
    /// persisted in sessions, so they must be stable and unique.
    pub fn new(backends: Vec<Arc<dyn AuthBackend>>) -> Self {
        let mut names = std::collections::HashSet::new();
        for backend in &backends {
            assert!(
                names.insert(backend.name().to_owned()),
                "duplicate authentication backend name: {}",
                backend.name()
            );
        }

        Self {
            backends: backends.into(),
            login_limiter: Arc::new(LoginRateLimiter::default()),
        }
    }

    /// Creates a configuration with a single backend.
    pub fn single(backend: Arc<dyn AuthBackend>) -> Self {
        Self::new(vec![backend])
    }

    /// Replace the login rate limiter.
    pub fn with_login_limiter(mut self, limiter: Arc<LoginRateLimiter>) -> Self {
        self.login_limiter = limiter;
        self
    }

    /// Return the shared login rate limiter.
    pub fn login_limiter(&self) -> Arc<LoginRateLimiter> {
        Arc::clone(&self.login_limiter)
    }

    pub(crate) fn backends(&self) -> &[Arc<dyn AuthBackend>] {
        self.backends.as_ref()
    }

    pub(crate) fn get(&self, name: &str) -> Option<&Arc<dyn AuthBackend>> {
        self.backends.iter().find(|backend| backend.name() == name)
    }
}

/// A source of users and credentials.
///
/// Implement this trait to plug a custom authentication mechanism into Lahak.
/// The built-in [`DatabaseBackend`] authenticates against Lahak's `lahak_users`
/// table.
#[async_trait]
pub trait AuthBackend: Send + Sync + 'static {
    /// A stable identifier for this backend.
    ///
    /// The name is stored in the session so that the same backend can load the
    /// user on subsequent requests. It must be unique within an
    /// [`AuthConfig`].
    fn name(&self) -> &str;

    /// Attempts to authenticate the given credentials.
    ///
    /// Return `Ok(None)` when the credentials do not match this backend so
    /// that the next configured backend can be tried. Return an error only
    /// when the backend itself failed.
    async fn authenticate(&self, credentials: &Credentials) -> Result<Option<User>, AuthError>;

    /// Loads the user for an existing session.
    async fn get_user(&self, user_id: Uuid) -> Result<Option<User>, AuthError>;

    /// Called after the user successfully logs in through this backend.
    ///
    /// The default does nothing. Backends that store login metadata, such as
    /// the built-in database backend's `last_login`, override it.
    async fn record_login(&self, _user: &User) -> Result<(), AuthError> {
        Ok(())
    }

    /// Returns all permissions this backend grants to the user.
    ///
    /// Backends that only authenticate can ignore this method; the default
    /// contributes no permissions.
    async fn get_all_permissions(&self, _user: &User) -> Result<HashSet<Permission>, AuthError> {
        Ok(HashSet::new())
    }

    /// Returns whether this backend grants `permission` to `user`.
    ///
    /// The default checks [`get_all_permissions`](Self::get_all_permissions).
    /// Implementations can override this with a more efficient lookup.
    async fn has_perm(&self, user: &User, permission: &Permission) -> Result<bool, AuthError> {
        Ok(self.get_all_permissions(user).await?.contains(permission))
    }
}

/// The built-in database-backed authentication backend.
#[derive(Debug, Clone)]
pub struct DatabaseBackend {
    pool: PgPool,
}

impl DatabaseBackend {
    /// Creates a backend that reads users from the given database pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Returns the underlying database pool.
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Grants permissions directly to a user.
    ///
    /// This only affects the built-in permission tables; custom backends that
    /// source permissions elsewhere are unaffected.
    pub async fn add_permissions(
        &self,
        user_id: Uuid,
        permissions: &[Permission],
    ) -> Result<u64, AuthError> {
        let permission_names = permissions
            .iter()
            .map(|permission| &permission.name)
            .collect::<Vec<_>>();

        sqlx::query(
            r#"
            INSERT INTO lahak_user_permissions (user_id, permission_id)
            SELECT $1, lahak_permissions.id
            FROM lahak_permissions
            WHERE lahak_permissions.name = ANY($2)
            ON CONFLICT (user_id, permission_id) DO NOTHING
            "#,
        )
        .bind(user_id)
        .bind(&permission_names)
        .execute(&self.pool)
        .await
        .map(|result| result.rows_affected())
        .map_err(Into::into)
    }
}

#[async_trait]
impl AuthBackend for DatabaseBackend {
    fn name(&self) -> &str {
        "database"
    }

    #[instrument(skip(self, credentials), fields(username = credentials.username()))]
    async fn authenticate(&self, credentials: &Credentials) -> Result<Option<User>, AuthError> {
        let opt_user: Option<User> =
            sqlx::query_as("SELECT * FROM lahak_users WHERE username = $1")
                .bind(credentials.username())
                .fetch_optional(&self.pool)
                .await?;

        if let Some(user) = opt_user {
            let pass_ok = check_password_tolerant(credentials.password(), &user.password_hash);
            if !user.is_active {
                return Ok(None);
            }
            match pass_ok {
                true => Ok(Some(user)),
                false => Ok(None),
            }
        } else {
            // Check the password against a dummy hash even when no user exists
            // to avoid leaking valid usernames through response timing. The
            // dummy hash uses the same hasher and work factor as stored hashes.
            let _ = check_password_tolerant(credentials.password(), &DUMMY_PASSWORD_HASH);
            Ok(None)
        }
    }

    async fn get_user(&self, user_id: Uuid) -> Result<Option<User>, AuthError> {
        let user = sqlx::query_as("SELECT * FROM lahak_users WHERE id = $1")
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?;

        Ok(user)
    }

    async fn record_login(&self, user: &User) -> Result<(), AuthError> {
        User::record_login(&self.pool, user.id).await?;
        Ok(())
    }

    async fn get_all_permissions(&self, user: &User) -> Result<HashSet<Permission>, AuthError> {
        let mut permissions: HashSet<Permission> = sqlx::query_as(
            r#"
                SELECT DISTINCT lahak_permissions.name
                FROM lahak_users
                JOIN lahak_user_permissions ON lahak_user_permissions.user_id = lahak_users.id
                JOIN lahak_permissions ON lahak_user_permissions.permission_id = lahak_permissions.id
                WHERE lahak_users.id = $1
                "#,
        )
        .bind(user.id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .collect();

        permissions.extend(
            sqlx::query_as::<_, Permission>(
                r#"
                SELECT DISTINCT lahak_permissions.name
                FROM lahak_users
                JOIN lahak_users_groups ON lahak_users.id = lahak_users_groups.user_id
                JOIN lahak_groups_permissions ON lahak_users_groups.group_id = lahak_groups_permissions.group_id
                JOIN lahak_permissions ON lahak_groups_permissions.permission_id = lahak_permissions.id
                WHERE lahak_users.id = $1
                "#,
            )
            .bind(user.id)
            .fetch_all(&self.pool)
            .await?,
        );

        Ok(permissions)
    }

    async fn has_perm(&self, user: &User, permission: &Permission) -> Result<bool, AuthError> {
        let exists = sqlx::query_scalar::<_, bool>(
            r#"
            SELECT EXISTS (
                SELECT 1
                FROM lahak_user_permissions
                JOIN lahak_permissions ON lahak_permissions.id = lahak_user_permissions.permission_id
                WHERE lahak_user_permissions.user_id = $1 AND lahak_permissions.name = $2
                UNION ALL
                SELECT 1
                FROM lahak_users_groups
                JOIN lahak_groups_permissions ON lahak_groups_permissions.group_id = lahak_users_groups.group_id
                JOIN lahak_permissions ON lahak_permissions.id = lahak_groups_permissions.permission_id
                WHERE lahak_users_groups.user_id = $1 AND lahak_permissions.name = $2
            )
            "#,
        )
        .bind(user.id)
        .bind(&permission.name)
        .fetch_one(&self.pool)
        .await?;

        Ok(exists)
    }
}
