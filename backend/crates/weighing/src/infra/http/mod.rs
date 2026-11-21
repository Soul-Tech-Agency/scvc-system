use std::sync::Arc;

use axum::Router;
use sqlx::PgPool;
use utoipa::OpenApi;

use crate::application::ports::harvest_catalog::HarvestCatalog;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::product_catalog::ProductCatalog;

#[derive(OpenApi)]
#[openapi()]
pub struct ApiDoc;

pub(crate) fn router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    products: Arc<dyn ProductCatalog>,
    memberships: Arc<dyn MembershipDirectory>,
    harvests: Arc<dyn HarvestCatalog>,
) -> Router {
    let _ = (pool, partners, products, memberships, harvests);
    todo!()
}
