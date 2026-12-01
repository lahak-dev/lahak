mod console;
mod disabled;
mod file;
mod lettre_adapter;
mod memory;
mod smtp;

pub use console::ConsoleBackend;
pub use disabled::DisabledBackend;
pub use file::FileBackend;
pub use lettre_adapter::LettreBackend;
pub use memory::{CapturedEmail, Inbox, MemoryBackend};
pub use smtp::SmtpBackend;
