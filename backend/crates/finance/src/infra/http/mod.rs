use axum::Router;
use sqlx::PgPool;
use utoipa::OpenApi;

use crate::FinancePorts;

#[derive(OpenApi)]
#[openapi()]
pub struct ApiDoc;

pub(crate) fn router(pool: PgPool, ports: FinancePorts) -> Router {
    let _ = (pool, ports);
    todo!()
}
