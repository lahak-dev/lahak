//! Single-use, expiring password reset tokens.
//!
//! Only a SHA-256 hash of each token is stored in the database, so a database
//! leak does not expose usable reset links. Issuing a new token invalidates
//! earlier tokens for the same user, and redeeming a token consumes it in the
//! same transaction that changes the password.

use std::time::Duration;

use djangohashers::make_password;
use rand::RngCore;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::models::User;

/// How long a password reset link remains valid.
pub const PASSWORD_RESET_TTL: Duration = Duration::from_secs(60 * 60);

/// A persisted password reset token.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct PasswordResetToken {
    /// Unique token record identifier.
    pub id: Uuid,
    /// User the token belongs to.
    pub user_id: Uuid,
    /// Time after which the token is no longer valid.
    pub expires_at: OffsetDateTime,
}

impl PasswordResetToken {
    /// Issues a new reset token for `user_id` and returns the raw token.
    ///
    /// The raw token is shown to the user only through the reset email. Earlier
    /// tokens for the user and any expired tokens are removed.
    pub async fn issue(pool: &PgPool, user_id: Uuid) -> Result<String, sqlx::Error> {
        let mut bytes = [0_u8; 32];
        rand::rng().fill_bytes(&mut bytes);
        let token = hex::encode(bytes);
        let token_hash = Self::hash(&token);
        let expires_at = OffsetDateTime::now_utc()
            + time::Duration::seconds(PASSWORD_RESET_TTL.as_secs() as i64);

        let mut transaction = pool.begin().await?;
        sqlx::query(
            "DELETE FROM lahak_password_reset_tokens \
             WHERE user_id = $1 OR expires_at <= now()",
        )
        .bind(user_id)
        .execute(&mut *transaction)
        .await?;
        sqlx::query(
            "INSERT INTO lahak_password_reset_tokens (user_id, token_hash, expires_at) \
             VALUES ($1, $2, $3)",
        )
        .bind(user_id)
        .bind(&token_hash)
        .bind(expires_at)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;

        Ok(token)
    }

    /// Returns the active user for a raw token, if the token is valid.
    pub async fn find_valid_user(pool: &PgPool, token: &str) -> Result<Option<User>, sqlx::Error> {
        if token.is_empty() {
            return Ok(None);
        }

        sqlx::query_as(
            "SELECT lahak_users.* \
             FROM lahak_users \
             JOIN lahak_password_reset_tokens \
               ON lahak_password_reset_tokens.user_id = lahak_users.id \
             WHERE lahak_password_reset_tokens.token_hash = $1 \
               AND lahak_password_reset_tokens.expires_at > now() \
               AND lahak_users.is_active",
        )
        .bind(Self::hash(token))
        .fetch_optional(pool)
        .await
    }

    /// Consumes a token and sets a new password for its user.
    ///
    /// Returns the user id on success. Invalid, expired, and already-used
    /// tokens return `Ok(None)`.
    pub async fn redeem(
        pool: &PgPool,
        token: &str,
        password: &str,
    ) -> Result<Option<Uuid>, sqlx::Error> {
        if token.is_empty() {
            return Ok(None);
        }

        let mut transaction = pool.begin().await?;
        let user_id = sqlx::query_scalar::<_, Uuid>(
            "DELETE FROM lahak_password_reset_tokens \
             WHERE token_hash = $1 AND expires_at > now() \
             RETURNING user_id",
        )
        .bind(Self::hash(token))
        .fetch_optional(&mut *transaction)
        .await?;

        let Some(user_id) = user_id else {
            transaction.rollback().await?;
            return Ok(None);
        };

        let updated =
            sqlx::query("UPDATE lahak_users SET password_hash = $1 WHERE id = $2 AND is_active")
                .bind(make_password(password))
                .bind(user_id)
                .execute(&mut *transaction)
                .await?;

        if updated.rows_affected() == 0 {
            transaction.rollback().await?;
            return Ok(None);
        }

        sqlx::query("DELETE FROM lahak_password_reset_tokens WHERE user_id = $1")
            .bind(user_id)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;

        Ok(Some(user_id))
    }

    fn hash(token: &str) -> Vec<u8> {
        Sha256::digest(token.as_bytes()).to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::PasswordResetToken;

    #[test]
    fn tokens_are_hashed_before_storage() {
        let hash = PasswordResetToken::hash("secret-token");

        assert_eq!(hash.len(), 32);
        assert_ne!(hash, b"secret-token");
    }
}
