pub(crate) mod cookie;
pub(crate) mod extensions;

use std::sync::Arc;

use axum::Router;
use shared_kernel::PageMeta;
use shared_kernel::http::ErrorBody;
use sqlx::PgPool;
use utoipa::OpenApi;

use crate::application::config::AuthConfig;
use crate::application::ports::user_directory::UserDirectory;

#[derive(OpenApi)]
#[openapi(components(schemas(ErrorBody, PageMeta)))]
pub struct ApiDoc;

pub(crate) fn router(
    pool: PgPool,
    users: Arc<dyn UserDirectory>,
    permission_catalog: Arc<[&'static str]>,
    config: AuthConfig,
) -> Router {
    let _ = (pool, users, permission_catalog, config);
    todo!()
}
