use std::convert::Infallible;

use super::{app::AppRegistry, configuration::Settings};
use axum::{
    async_trait,
    extract::{FromRef, FromRequestParts},
    http::request::Parts,
};
use deadpool_postgres::Pool;

#[derive(Clone)]
pub struct AppState {
    pub settings: Settings,
    pub db_pool: Pool,
    pub registry: AppRegistry,
}

#[async_trait]
impl<S> FromRequestParts<S> for AppState
where
    Self: FromRef<S>, // <---- added this line
    S: Send + Sync,
{
    type Rejection = Infallible;

    async fn from_request_parts(_parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Ok(Self::from_ref(state))
    }
}
