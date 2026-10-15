use axum::Router;
use sqlx::PgPool;
use utoipa::OpenApi;

#[derive(OpenApi)]
pub struct ApiDoc;

pub fn router(_pool: PgPool) -> Router {
    Router::new()
}
