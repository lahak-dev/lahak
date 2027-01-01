use std::{collections::HashMap, sync::Arc};

use crate::http::cache::{cacheable, ETag, LastModified, Validators};
use crate::state::AppState;
use axum::{
    extract::{Extension, Path},
    http::{header, HeaderMap, HeaderValue, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use rust_embed::{EmbeddedFile, RustEmbed};

/// Framework-owned assets shared by every app, embedded from `lahak-core`.
#[derive(RustEmbed, Clone)]
#[folder = "$OUT_DIR/assets/"]
pub struct CoreAssets;

/// A type-erased view of one app's compile-time embedded static assets.
#[derive(Clone)]
pub struct AppStaticAssets {
    get: fn(&str) -> Option<EmbeddedFile>,
    iter: fn() -> Vec<String>,
}

impl AppStaticAssets {
    /// Adapt a `RustEmbed` asset type for registration with an app.
    pub fn from_embed<T>() -> Self
    where
        T: RustEmbed + Clone + Send + Sync + 'static,
    {
        Self {
            get: embedded_get::<T>,
            iter: embedded_paths::<T>,
        }
    }

    /// Return the files exposed by this provider, including any compressed
    /// sidecars such as `.gz` files.
    pub fn paths(&self) -> Vec<String> {
        (self.iter)()
    }

    /// Read one embedded file by its path relative to the app's asset root.
    pub fn get(&self, path: &str) -> Option<EmbeddedFile> {
        (self.get)(path)
    }
}

fn embedded_get<T: RustEmbed>(path: &str) -> Option<EmbeddedFile> {
    T::get(path)
}

fn embedded_paths<T: RustEmbed>() -> Vec<String> {
    T::iter().map(|path| path.into_owned()).collect()
}

/// Build the app-assets endpoint for all registered asset providers.
pub fn get_static_routes(registrations: &[crate::app::AppRegistration]) -> Router<AppState> {
    let assets = registrations
        .iter()
        .flat_map(|app| {
            app.static_assets
                .as_ref()
                .map(|assets| (app.id.clone(), assets.clone()))
                .into_iter()
                .chain(app.named_static_assets.iter().cloned())
        })
        .collect::<HashMap<_, _>>();

    if assets.is_empty() {
        return Router::new();
    }

    Router::new()
        .route("/static/{app_id}/{*path}", get(serve_app_asset))
        .layer(Extension(Arc::new(assets)))
}

/// Build a static route that serves one asset provider under an explicit
/// `/static/<namespace>/` prefix.
pub fn named_static_routes(namespace: &str, provider: AppStaticAssets) -> Router<AppState> {
    Router::new()
        .route(
            &format!("/static/{namespace}/{{*path}}"),
            get(serve_named_asset),
        )
        .layer(Extension(provider))
}

/// Serve a core framework asset as the router fallback.
///
/// Core assets live at the site root (`/css/...`, `/js/...`) and are embedded
/// at compile time.
pub async fn serve_core_asset(uri: Uri, headers: HeaderMap) -> Response {
    let path = uri.path().trim_start_matches('/');
    let Some(original) = CoreAssets::get(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let compressed = accepts_gzip(&headers)
        .then(|| CoreAssets::get(&format!("{path}.gz")))
        .flatten();
    embedded_asset_response(original, compressed, &headers)
}

async fn serve_app_asset(
    Path((app_id, path)): Path<(String, String)>,
    Extension(assets): Extension<Arc<HashMap<String, AppStaticAssets>>>,
    headers: HeaderMap,
) -> Response {
    let Some(provider) = assets.get(&app_id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    serve_provider_asset(provider, &path, &headers)
}

async fn serve_named_asset(
    Path(path): Path<String>,
    Extension(provider): Extension<AppStaticAssets>,
    headers: HeaderMap,
) -> Response {
    serve_provider_asset(&provider, &path, &headers)
}

fn serve_provider_asset(provider: &AppStaticAssets, path: &str, headers: &HeaderMap) -> Response {
    let Some(original) = provider.get(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let compressed = accepts_gzip(headers)
        .then(|| provider.get(&format!("{path}.gz")))
        .flatten();
    embedded_asset_response(original, compressed, headers)
}

fn embedded_asset_response(
    original: EmbeddedFile,
    compressed: Option<EmbeddedFile>,
    headers: &HeaderMap,
) -> Response {
    let content_type = original.metadata.mimetype().to_owned();
    let (asset, content_encoding) = match compressed {
        Some(asset) => (asset, Some("gzip")),
        None => (original, None),
    };

    let mut validators = Validators::from(ETag::from_body(asset.data.as_ref()));
    if let Some(last_modified) = asset
        .metadata
        .last_modified()
        .and_then(LastModified::from_unix_seconds)
    {
        validators = validators.with_last_modified(last_modified);
    }

    let mut response = cacheable(asset.data.into_owned(), &validators, None, headers);
    response
        .headers_mut()
        .insert(header::VARY, HeaderValue::from_static("accept-encoding"));
    if response.status() == StatusCode::OK {
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_str(&content_type).expect("asset MIME types are valid header values"),
        );
        if let Some(encoding) = content_encoding {
            response
                .headers_mut()
                .insert(header::CONTENT_ENCODING, HeaderValue::from_static(encoding));
        }
    }
    response
}

fn accepts_gzip(headers: &HeaderMap) -> bool {
    headers
        .get(header::ACCEPT_ENCODING)
        .and_then(|value| value.to_str().ok())
        .into_iter()
        .flat_map(|header| header.split(','))
        .any(|encoding| {
            let mut parts = encoding.trim().split(';');
            let name = parts.next().unwrap_or_default().trim();
            if name != "gzip" && name != "*" {
                return false;
            }
            parts
                .find_map(|part| part.trim().strip_prefix("q="))
                .and_then(|quality| quality.parse::<f32>().ok())
                .unwrap_or(1.0)
                > 0.0
        })
}
