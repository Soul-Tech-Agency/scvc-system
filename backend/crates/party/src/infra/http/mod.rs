use std::sync::Arc;

use axum::Router;
use sqlx::PgPool;
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(components(schemas(shared_kernel::http::ErrorBody, shared_kernel::PageMeta)))]
pub struct ApiDoc;

pub(crate) fn router(_pool: PgPool, _permission_catalog: Arc<[&'static str]>) -> Router {
    todo!()
}
