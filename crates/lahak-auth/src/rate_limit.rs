//! In-process login rate limiting.
//!
//! The limiter is a defence-in-depth control: it reduces brute-force attempts
//! and protects the password-hashing work factor from unauthenticated load. It
//! is intentionally per process, so production deployments should also apply a
//! rate limit at the reverse proxy or gateway.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const DEFAULT_PER_USER_MAX_FAILURES: u32 = 10;
const DEFAULT_PER_USER_WINDOW: Duration = Duration::from_secs(5 * 60);
const DEFAULT_PER_USER_LOCKOUT: Duration = Duration::from_secs(5 * 60);
const DEFAULT_GLOBAL_MAX_ATTEMPTS: u32 = 120;
const DEFAULT_GLOBAL_WINDOW: Duration = Duration::from_secs(60);

/// A per-process login rate limiter shared by all login handlers in one app.
#[derive(Clone)]
pub struct LoginRateLimiter {
    inner: Arc<Mutex<State>>,
    per_user_max_failures: u32,
    per_user_window: Duration,
    per_user_lockout: Duration,
    global_max_attempts: u32,
    global_window: Duration,
}

impl std::fmt::Debug for LoginRateLimiter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginRateLimiter")
            .field("per_user_max_failures", &self.per_user_max_failures)
            .field("per_user_window", &self.per_user_window)
            .field("per_user_lockout", &self.per_user_lockout)
            .field("global_max_attempts", &self.global_max_attempts)
            .field("global_window", &self.global_window)
            .finish_non_exhaustive()
    }
}

struct State {
    users: HashMap<String, Bucket>,
    global: Bucket,
    last_cleanup: Instant,
}

#[derive(Clone, Copy)]
struct Bucket {
    started: Instant,
    count: u32,
    locked_until: Option<Instant>,
}

impl Bucket {
    fn new(now: Instant) -> Self {
        Self {
            started: now,
            count: 0,
            locked_until: None,
        }
    }

    fn reset(&mut self, now: Instant) {
        self.started = now;
        self.count = 0;
        self.locked_until = None;
    }
}

impl Default for LoginRateLimiter {
    fn default() -> Self {
        Self::new(
            DEFAULT_PER_USER_MAX_FAILURES,
            DEFAULT_PER_USER_WINDOW,
            DEFAULT_PER_USER_LOCKOUT,
            DEFAULT_GLOBAL_MAX_ATTEMPTS,
            DEFAULT_GLOBAL_WINDOW,
        )
    }
}

impl LoginRateLimiter {
    /// Build a limiter with explicit thresholds.
    ///
    /// Zero values are clamped so a misconfiguration cannot disable the
    /// limiter accidentally.
    pub fn new(
        per_user_max_failures: u32,
        per_user_window: Duration,
        per_user_lockout: Duration,
        global_max_attempts: u32,
        global_window: Duration,
    ) -> Self {
        let now = Instant::now();
        Self {
            inner: Arc::new(Mutex::new(State {
                users: HashMap::new(),
                global: Bucket::new(now),
                last_cleanup: now,
            })),
            per_user_max_failures: per_user_max_failures.max(1),
            per_user_window: non_zero(per_user_window),
            per_user_lockout: non_zero(per_user_lockout),
            global_max_attempts: global_max_attempts.max(1),
            global_window: non_zero(global_window),
        }
    }

    /// Check whether an attempt may proceed.
    ///
    /// Returns `Err(retry_after)` when the key is locked or the global attempt
    /// budget is exhausted. A successful check consumes one global attempt.
    pub fn check(&self, key: &str) -> Result<(), Duration> {
        let now = Instant::now();
        let mut state = self.lock();
        state.cleanup(now, self.per_user_window, self.per_user_lockout);

        if let Some(bucket) = state.users.get_mut(key) {
            if let Some(until) = bucket.locked_until {
                if until > now {
                    return Err(until.saturating_duration_since(now));
                }
                bucket.reset(now);
            } else if now.saturating_duration_since(bucket.started) >= self.per_user_window {
                bucket.reset(now);
            }
        }

        if now.saturating_duration_since(state.global.started) >= self.global_window {
            state.global.reset(now);
        }
        if state.global.count >= self.global_max_attempts {
            let retry_after = self
                .global_window
                .saturating_sub(now.saturating_duration_since(state.global.started));
            return Err(retry_after.max(Duration::from_secs(1)));
        }

        state.global.count = state.global.count.saturating_add(1);
        Ok(())
    }

    /// Record a failed authentication attempt for a key.
    pub fn record_failure(&self, key: &str) {
        let now = Instant::now();
        let mut state = self.lock();
        let bucket = state
            .users
            .entry(key.to_owned())
            .or_insert_with(|| Bucket::new(now));

        if let Some(until) = bucket.locked_until {
            if until > now {
                return;
            }
            bucket.reset(now);
        } else if now.saturating_duration_since(bucket.started) >= self.per_user_window {
            bucket.reset(now);
        }

        bucket.count = bucket.count.saturating_add(1);
        if bucket.count >= self.per_user_max_failures {
            bucket.locked_until = Some(now + self.per_user_lockout);
        }
    }

    /// Clear failures after a successful authentication.
    pub fn record_success(&self, key: &str) {
        self.lock().users.remove(key);
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl State {
    fn cleanup(&mut self, now: Instant, window: Duration, lockout: Duration) {
        if now.saturating_duration_since(self.last_cleanup) < window {
            return;
        }

        let retention = window.saturating_add(lockout);
        self.users.retain(|_, bucket| {
            bucket
                .locked_until
                .is_some_and(|locked_until| locked_until > now)
                || now.saturating_duration_since(bucket.started) < retention
        });
        self.last_cleanup = now;
    }
}

/// Build the key used by the login limiter.
///
/// Including the client address prevents one attacker from locking out a
/// username from a different address. When connection information is not
/// available, the username-only key still limits repeated attempts.
pub fn login_attempt_key(username: &str, address: Option<IpAddr>) -> String {
    let username = username.trim().to_lowercase();
    let username = if username.is_empty() {
        "<empty>".to_owned()
    } else {
        username
    };

    match address {
        Some(address) => format!("{address}|{username}"),
        None => format!("unknown|{username}"),
    }
}

fn non_zero(duration: Duration) -> Duration {
    if duration.is_zero() {
        Duration::from_millis(1)
    } else {
        duration
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_user_failures_lock_and_success_resets() {
        let limiter = LoginRateLimiter::new(
            2,
            Duration::from_secs(60),
            Duration::from_secs(60),
            100,
            Duration::from_secs(60),
        );

        assert!(limiter.check("user").is_ok());
        limiter.record_failure("user");
        assert!(limiter.check("user").is_ok());
        limiter.record_failure("user");
        assert!(limiter.check("user").is_err());

        limiter.record_success("user");
        assert!(limiter.check("user").is_ok());
    }

    #[test]
    fn global_budget_is_enforced() {
        let limiter = LoginRateLimiter::new(
            100,
            Duration::from_secs(60),
            Duration::from_secs(60),
            2,
            Duration::from_secs(60),
        );

        assert!(limiter.check("a").is_ok());
        assert!(limiter.check("b").is_ok());
        let retry_after = limiter.check("c").unwrap_err();
        assert!(retry_after > Duration::ZERO);
    }

    #[test]
    fn keys_include_the_client_address_and_normalize_usernames() {
        assert_eq!(
            login_attempt_key("  Alice ", Some("192.0.2.1".parse().unwrap())),
            "192.0.2.1|alice"
        );
        assert_eq!(login_attempt_key("", None), "unknown|<empty>");
    }
}
