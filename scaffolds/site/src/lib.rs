#![warn(missing_docs)]

//! A website built with Lahak.
//!
//! The site re-exports the framework's authentication and core modules and
//! mounts the application modules registered in [`apps`].

pub use lahak::{auth, core};

/// Application modules mounted by this site.
pub mod apps;
