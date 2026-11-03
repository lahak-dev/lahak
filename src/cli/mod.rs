//! Application CLI facade.
//!
//! Generic command parsing and database/configuration commands live in
//! `lahak-core`; the application keeps only server orchestration here.

pub mod collect_static;

pub use lahak_core::cli::{args, dump_config, migrate, run_server};
