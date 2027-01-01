#![warn(missing_docs)]

//! Reusable core components shared by Lahak applications.
//!
//! This crate provides the application shell, configuration, CLI plumbing,
//! forms, localization, mail, migrations, static assets, and HTTP helpers used
//! by [`lahak`](https://docs.rs/lahak) and its feature crates. Most
//! applications depend on the umbrella `lahak` crate instead of using
//! `lahak-core` directly.

/// Admin site contracts and shared admin metadata.
pub mod admin;
/// Application registration, URL roots, and CLI command registration.
pub mod app;
/// Project checks with stable identifiers and severity levels.
pub mod checks;
/// The shared command-line interface and built-in commands.
pub mod cli;
/// Layered configuration loading and application settings.
pub mod configuration;
/// CSRF token generation, cookies, and request validation.
pub mod csrf;
/// PostgreSQL connection helpers.
pub mod db;
/// Axum extractors used by Lahak handlers and templates.
pub mod extractors;
/// Syndication feed generation for RSS 2.0 and Atom 1.0.
pub mod feed;
/// Forms, widgets, validation, and rendering.
pub mod forms;
/// HTTP middleware and security helpers.
pub mod http;
/// Localization, language negotiation, and template filters.
pub mod i18n;
/// Locale-aware date, time, and number formatting.
pub mod l10n;
/// Provider-neutral email messages and delivery backends.
pub mod mail;
/// Session-backed flash messages.
pub mod messages;
/// App-owned, dependency-aware database migrations.
pub mod migrations;
/// Shared application state passed to handlers.
pub mod state;
/// Compile-time embedded static asset serving.
pub mod static_assets;
/// Tracing and telemetry initialization.
pub mod telemetry;
/// Named routes and URL reversing.
pub mod urls;

pub use axum;
pub use i18n::LOCALES;
pub use validator;
