pub mod admin;
pub mod app;
pub mod checks;
pub mod cli;
pub mod configuration;
pub mod csrf;
pub mod db;
pub mod extractors;
pub mod forms;
pub mod http;
pub mod i18n;
pub mod messages;
pub mod migrations;
pub mod state;
pub mod static_assets;
pub mod telemetry;

pub use i18n::LOCALES;
