use std::fmt::Display;

use tower_sessions::Session;

/// Severity of a flash message.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub enum MessageLevel {
    /// The operation succeeded.
    Success,
    /// The operation completed with a warning.
    Warning,
    /// The operation failed.
    Error,
}

impl Display for MessageLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MessageLevel::Success => write!(f, "success"),
            MessageLevel::Warning => write!(f, "warning"),
            MessageLevel::Error => write!(f, "error"),
        }
    }
}

/// One flash message stored in the session.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct Message {
    /// Message text.
    pub text: String,
    /// Message severity.
    pub level: MessageLevel,
}

impl Message {
    fn new(text: String, level: MessageLevel) -> Self {
        Self { text, level }
    }
}

/// Adds a message to the session. If there are already messages in the session,
/// the new message is appended to the existing list. If retrieving messages fails,
/// it logs an error and attempts to insert the new message anyway.
///
/// # Arguments
///
/// * `session` - A reference to the current user session.
/// * `message` - The message to be added to the session.
pub async fn add_message(session: &Session, text: String, level: MessageLevel) {
    let messages = session.get::<Vec<Message>>("messages").await;
    let message = Message::new(text, level);
    if let Ok(messages) = messages {
        let mut messages = messages.unwrap_or_default();
        messages.push(message);
        let _ = session.insert("messages", &messages).await;
    } else {
        tracing::error!("Failed to get messages from session, trying to insert anyway");
        let _ = session.insert("messages", &vec![message]).await;
    }
}

/// Retrieves and removes all messages from the session. If there are no messages
/// or if retrieving messages fails, it logs an error and returns `None`.
///
/// # Arguments
///
/// * `session` - A reference to the current user session.
///
/// # Returns
///
/// An `Option<Vec<String>>` containing the list of messages if successful and non-empty,
/// or `None` if there are no messages or an error occurs.
pub async fn get_messages(session: &Session) -> Option<Vec<Message>> {
    let messages = session.remove::<Vec<Message>>("messages").await;
    if let Ok(messages) = messages {
        messages.filter(|messages| !messages.is_empty())
    } else {
        tracing::error!("Failed to get messages from session");
        None
    }
}
