use axum::Router;
use sqlx::PgPool;
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi()]
pub struct ApiDoc;

pub(crate) fn router(pool: PgPool) -> Router {
    let _ = pool;
    todo!()
}
