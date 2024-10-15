use std::sync::Arc;

use axum::response::IntoResponse;
use axum::response::Response;
use axum::routing::get;
use axum::Router;

use crate::auth::backend::AuthSession;

use super::extractors::TemplateMeta;
use super::state::AppState;

#[async_trait::async_trait]
pub trait AdminModel: Send + Sync + 'static {
    /// The title to display in the admin site. Will be translated with fluent
    fn get_title(&self) -> &'static str;

    /// The model name (will be used in URLs, created permission, etc)
    fn get_model_name(&self) -> &'static str;

    /// The group title to display in the admin site. Will be translated with fluent
    fn get_group_title(&self) -> &'static str;

    async fn list(&self, meta: TemplateMeta, auth_session: AuthSession) -> Response {
        format!("List {}", self.get_model_name()).into_response()
    }

    fn get_routes(self: Arc<Self>) -> Router<AppState> {
        Router::new().route(
            "/",
            get(move |meta: TemplateMeta, auth_session: AuthSession| {
                let admin_model = Arc::clone(&self);
                async move { admin_model.list(meta, auth_session).await }
            }),
        )
    }
}
