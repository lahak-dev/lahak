use std::path::PathBuf;

use async_trait::async_trait;
use lettre::transport::file::AsyncFileTransport;
use lettre::{AsyncTransport, Tokio1Executor};

use crate::mail::{EmailBackend, EmailError, EmailMessage, SendReceipt};

/// Writes messages as `.eml` files, with optional envelope JSON.
#[derive(Clone, Debug)]
pub struct FileBackend {
    transport: AsyncFileTransport<Tokio1Executor>,
}

impl FileBackend {
    /// Create a file backend that writes to `path`.
    ///
    /// The directory is created if it does not exist. Lettre does not create
    /// it automatically.
    pub fn new(path: impl Into<PathBuf>) -> Result<Self, EmailError> {
        let path = path.into();
        std::fs::create_dir_all(&path).map_err(|error| EmailError::backend("file", error))?;

        Ok(Self {
            transport: AsyncFileTransport::with_envelope(path),
        })
    }
}

#[async_trait]
impl EmailBackend for FileBackend {
    fn name(&self) -> &'static str {
        "file"
    }

    async fn send(&self, message: &EmailMessage) -> Result<SendReceipt, EmailError> {
        let message = message.to_lettre_message()?;
        let message_id = self
            .transport
            .send(message)
            .await
            .map_err(|error| EmailError::backend(self.name(), error))?;

        Ok(SendReceipt::new(self.name()).with_message_id(message_id))
    }
}
