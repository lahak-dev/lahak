//! Implementes a tokio-postgres-store for tower-sessions

use async_trait::async_trait;
use deadpool_postgres::{GenericClient, Object, Pool, PoolError};
use tower_sessions::cookie::time::OffsetDateTime;
use tower_sessions_core::{
    session::{Id, Record},
    session_store, ExpiredDeletion, SessionStore,
};

const TABLE_NAME: &str = "sessions";

#[derive(Debug, Clone)]
pub struct PostgreSQLStore {
    pool: Pool,
}

impl PostgreSQLStore {
    pub fn new(pool: Pool) -> Self {
        Self { pool }
    }

    async fn get_conn(&self) -> Result<Object, PostgreSQLStoreError> {
        self.pool
            .get()
            .await
            .map_err(PostgreSQLStoreError::ConnectionError)
    }
}

#[async_trait]
impl SessionStore for PostgreSQLStore {
    async fn save(&self, record: &Record) -> session_store::Result<()> {
        let conn = self.get_conn().await?;

        let query = format!(
            r#"
        INSERT INTO "{TABLE_NAME}" 
        (id, data, expires) VALUES ($1, $2, $3)
        ON CONFLICT (id) DO UPDATE
        SET
            data = excluded.data,
            expires = excluded.expires,

        "#
        );
        conn.execute(
            &query,
            &[
                &record.id.to_string(),
                &rmp_serde::to_vec(&record).map_err(PostgreSQLStoreError::Encode)?,
                &record.expiry_date,
            ],
        )
        .await
        .map_err(PostgreSQLStoreError::DBError)?;

        Ok(())
    }

    async fn load(&self, session_id: &Id) -> session_store::Result<Option<Record>> {
        let conn = self.get_conn().await?;
        let query = format!(
            r#"
        SELECT data from "{TABLE_NAME}"
        WHERE id = $1 AND expires > $2
        "#
        );
        let raw_record = conn
            .query_opt(
                &query,
                &[&session_id.to_string(), &OffsetDateTime::now_utc()],
            )
            .await
            .map_err(PostgreSQLStoreError::DBError)?;

        if let Some(row) = raw_record {
            let data: Vec<u8> = row.get(0);
            Ok(rmp_serde::from_slice(&data).map_err(PostgreSQLStoreError::Decode)?)
        } else {
            Ok(None)
        }
    }

    async fn delete(&self, session_id: &Id) -> session_store::Result<()> {
        let conn = self.get_conn().await?;
        let query = format!(r#"DELETE FROM "{TABLE_NAME}" WHERE id = $1"#);
        conn.execute(&query, &[&session_id.to_string()])
            .await
            .map_err(PostgreSQLStoreError::DBError)?;

        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
enum PostgreSQLStoreError {
    #[error(transparent)]
    ConnectionError(#[from] PoolError),
    #[error(transparent)]
    DBError(#[from] tokio_postgres::Error),
    #[error(transparent)]
    Encode(#[from] rmp_serde::encode::Error),
    #[error(transparent)]
    Decode(#[from] rmp_serde::decode::Error),
}

impl From<PostgreSQLStoreError> for session_store::Error {
    fn from(err: PostgreSQLStoreError) -> Self {
        match err {
            PostgreSQLStoreError::ConnectionError(inner) => {
                session_store::Error::Backend(inner.to_string())
            }
            PostgreSQLStoreError::DBError(inner) => {
                session_store::Error::Backend(inner.to_string())
            }
            PostgreSQLStoreError::Encode(inner) => session_store::Error::Encode(inner.to_string()),
            PostgreSQLStoreError::Decode(inner) => session_store::Error::Decode(inner.to_string()),
        }
    }
}

#[async_trait]
impl ExpiredDeletion for PostgreSQLStore {
    async fn delete_expired(&self) -> session_store::Result<()> {
        let conn = self.get_conn().await?;
        let query =
            format!(r#"DELETE FROM "{TABLE_NAME}" WHERE expires < now() at time zone 'utc'"#);
        conn.execute(&query, &[])
            .await
            .map_err(PostgreSQLStoreError::DBError)?;

        Ok(())
    }
}
