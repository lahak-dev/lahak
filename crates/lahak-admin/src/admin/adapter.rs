//! Adapters between the typed CRUD layer and the object-safe admin registry.

use std::marker::PhantomData;

use axum::Router;
use lahak_core::admin::{AdminMeta, AdminModule};
use lahak_core::state::AppState;

use super::module::AdminCrudModule;

/// Object-safe adapter for a typed [`AdminCrudModule`].
///
/// The admin site stores modules as `Box<dyn AdminModule>`. A CRUD module has
/// associated form types and therefore cannot itself be stored that way; this
/// marker carries its type through the registry while delegating metadata and
/// routes to the CRUD implementation.
pub struct CrudAdminModule<M>(PhantomData<M>);

impl<M> CrudAdminModule<M>
where
    M: AdminCrudModule,
{
    const fn new() -> Self {
        Self(PhantomData)
    }
}

impl<M> AdminModule for CrudAdminModule<M>
where
    M: AdminCrudModule,
{
    fn metadata(&self) -> &'static AdminMeta {
        M::META
    }

    fn routes(&self) -> Router<AppState> {
        M::get_routes()
    }
}

/// Register a typed CRUD module with an [`AppRegistration`].
///
/// [`AppRegistration`]: lahak_core::app::AppRegistration
///
/// # Example
///
/// ```rust,ignore
/// .with_admin_module(lahak_admin::crud::<UserAdmin>())
/// ```
pub const fn crud<M>() -> CrudAdminModule<M>
where
    M: AdminCrudModule,
{
    CrudAdminModule::new()
}
