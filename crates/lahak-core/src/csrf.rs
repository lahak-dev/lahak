//! Derivation and verification helpers for CSRF signing material.
//!
//! The application secret is a master key. CSRF uses two purpose-specific
//! values derived from it, so the same stable secret can safely support other
//! signed values in the future.

use axum::http::header::COOKIE;
use axum::http::HeaderMap;
use base64ct::{Base64, Encoding};
use cookie::{Cookie, CookieJar, Key};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::Sha256;

/// Default CSRF cookie name before any `__Host-` prefix is applied.
pub const CSRF_COOKIE_NAME: &str = "Csrf_Token";

const CSRF_KEY_INFO: &[u8] = b"lahak/csrf/cookie-key/v1";
const CSRF_SALT_INFO: &[u8] = b"lahak/csrf/form-salt/v1";
const MIN_SECRET_LENGTH: usize = 32;

/// Derived CSRF cookie key and form-token HMAC salt.
#[derive(Clone)]
pub struct CsrfMaterial {
    /// Derived signing key.
    pub key: Key,
    /// Derived salt.
    pub salt: String,
}

/// One previous CSRF secret accepted during rotation.
#[derive(Clone)]
pub struct CsrfFallback {
    /// Signing key derived from the previous secret.
    pub key: Key,
    /// Salt derived from the previous secret.
    pub salt: String,
    /// Cookie name associated with the previous secret.
    pub cookie_name: String,
}

/// Previous CSRF secrets used only for verification.
#[derive(Clone, Default)]
pub struct CsrfFallbacks {
    /// Retained fallback secrets.
    pub entries: Vec<CsrfFallback>,
}

impl CsrfFallbacks {
    /// Return whether no fallback secrets are configured.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Return the full CSRF cookie name for the configured prefix policy.
pub fn csrf_cookie_name(prefix_with_host: bool) -> String {
    if prefix_with_host {
        format!("__Host-{CSRF_COOKIE_NAME}")
    } else {
        CSRF_COOKIE_NAME.to_owned()
    }
}

/// Derive the CSRF cookie key and form-token salt from the master secret.
pub fn derive_csrf_material(secret: &str) -> Result<CsrfMaterial, &'static str> {
    if secret.len() < MIN_SECRET_LENGTH {
        return Err("application secret must be at least 32 bytes");
    }

    let hk = Hkdf::<Sha256>::new(None, secret.as_bytes());
    let mut key_bytes = [0u8; 64];
    hk.expand(CSRF_KEY_INFO, &mut key_bytes)
        .map_err(|_| "could not derive CSRF cookie key")?;
    let mut salt_bytes = [0u8; 32];
    hk.expand(CSRF_SALT_INFO, &mut salt_bytes)
        .map_err(|_| "could not derive CSRF form salt")?;

    Ok(CsrfMaterial {
        key: Key::from(&key_bytes),
        salt: Base64::encode_string(&salt_bytes),
    })
}

/// Derive fallback CSRF material for rotation.
pub fn derive_csrf_fallbacks(
    secrets: &[String],
    cookie_name: &str,
) -> Result<CsrfFallbacks, &'static str> {
    let mut entries = Vec::with_capacity(secrets.len());
    for secret in secrets {
        let material = derive_csrf_material(secret)?;
        entries.push(CsrfFallback {
            key: material.key,
            salt: material.salt,
            cookie_name: cookie_name.to_owned(),
        });
    }
    Ok(CsrfFallbacks { entries })
}

/// Verify a submitted token against a previous CSRF secret.
///
/// This is used only when the current key/salt rejects the submission. The
/// cookie must still decrypt with the fallback key, and the form token must
/// match the fallback salt.
pub(crate) fn verify_fallback(
    headers: &HeaderMap,
    fallbacks: &CsrfFallbacks,
    form_authenticity_token: &str,
) -> bool {
    if fallbacks.is_empty() {
        return false;
    }

    let jar = cookie_jar(headers);
    for fallback in &fallbacks.entries {
        let Some(cookie) = jar.private(&fallback.key).get(&fallback.cookie_name) else {
            continue;
        };
        if verify_hmac(&fallback.salt, cookie.value(), form_authenticity_token) {
            return true;
        }
    }
    false
}

fn verify_hmac(salt: &str, cookie_token: &str, form_authenticity_token: &str) -> bool {
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(salt.as_bytes()) else {
        return false;
    };
    mac.update(cookie_token.as_bytes());
    let Ok(signature) = Base64::decode_vec(form_authenticity_token) else {
        return false;
    };
    mac.verify_slice(&signature).is_ok()
}

fn cookie_jar(headers: &HeaderMap) -> CookieJar {
    let mut jar = CookieJar::new();
    for value in headers.get_all(COOKIE) {
        let Ok(value) = value.to_str() else {
            continue;
        };
        for cookie in value.split(';') {
            if let Ok(cookie) = Cookie::parse_encoded(cookie.to_owned()) {
                jar.add_original(cookie);
            }
        }
    }
    jar
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derived_material_is_stable_and_secret_dependent() {
        let first = derive_csrf_material(&"a".repeat(32)).unwrap();
        let second = derive_csrf_material(&"a".repeat(32)).unwrap();
        let other = derive_csrf_material(&"b".repeat(32)).unwrap();

        assert_eq!(first.key, second.key);
        assert_eq!(first.salt, second.salt);
        assert_ne!(first.key, other.key);
        assert_ne!(first.salt, other.salt);
    }

    #[test]
    fn short_secrets_are_rejected() {
        assert!(derive_csrf_material("short").is_err());
    }

    #[test]
    fn fallback_cookie_name_matches_prefix_policy() {
        assert_eq!(csrf_cookie_name(false), "Csrf_Token");
        assert_eq!(csrf_cookie_name(true), "__Host-Csrf_Token");
    }

    #[test]
    fn fallback_verification_uses_the_old_key_and_salt() {
        use axum::http::{header, HeaderValue, Request};
        use base64ct::Encoding;
        use hmac::{Hmac, Mac};
        use sha2::Sha256;

        let old = derive_csrf_material(&"o".repeat(32)).unwrap();
        let cookie_token = "old-cookie-token";
        let mut mac = Hmac::<Sha256>::new_from_slice(old.salt.as_bytes()).unwrap();
        mac.update(cookie_token.as_bytes());
        let form_token = Base64::encode_string(&mac.finalize().into_bytes());

        let mut jar = CookieJar::new();
        let mut cookie = Cookie::new(CSRF_COOKIE_NAME, cookie_token);
        cookie.set_path("/");
        jar.private_mut(&old.key).add(cookie);
        let cookie_header = jar.delta().next().unwrap().encoded().to_string();

        let request = Request::builder()
            .header(
                header::COOKIE,
                HeaderValue::from_str(&cookie_header).unwrap(),
            )
            .body(())
            .unwrap();
        let (parts, _) = request.into_parts();
        let fallbacks = CsrfFallbacks {
            entries: vec![CsrfFallback {
                key: old.key,
                salt: old.salt,
                cookie_name: CSRF_COOKIE_NAME.to_owned(),
            }],
        };

        assert!(verify_fallback(&parts.headers, &fallbacks, &form_token));
    }
}
