// Application settings
pub(crate) const DEFAULT_PORT: u16 = 8000;
pub(crate) const DEFAULT_HOST: &str = "127.0.0.1";
pub(crate) const DEFAULT_DEBUG: bool = true;
pub(crate) const DEFAULT_PRODUCTION: bool = false;
pub(crate) const DEFAULT_BASE_URL: &str = "http://127.0.0.1";
pub(crate) const DEFAULT_LANGUAGE: &str = "en-US";
pub(crate) const DEFAULT_SUPPORTED_LANGUAGES: &[&str] = &["en-US", "he"];
pub(crate) const DEFAULT_DIRECTION: &str = "ltr";
pub(crate) const DEFAULT_SITE_NAME: &str = "Lahak";
pub(crate) const DEFAULT_APPEND_SLASH: bool = true;

// Database settings
pub(crate) const DEFAULT_DB_USER: &str = "postgres";
pub(crate) const DEFAULT_DB_PASSWORD: &str = "";
pub(crate) const DEFAULT_DB_HOST: &str = "localhost";
pub(crate) const DEFAULT_DB_PORT: u16 = 5432;
pub(crate) const DEFAULT_DB_NAME: &str = "lahak";
pub(crate) const DEFAULT_DB_REQUIRE_TLS: bool = false;
pub(crate) const DEFAULT_ADMIN_URL: &str = "/admin";

// Email settings
pub(crate) const DEFAULT_EMAIL_FROM: &str = "Lahak <no-reply@localhost>";
pub(crate) const DEFAULT_EMAIL_HOST: &str = "localhost";
