use std::sync::Arc;

use axum::Router;
use sqlx::PgPool;
use utoipa::OpenApi;

use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;

#[derive(OpenApi)]
#[openapi()]
pub struct ApiDoc;

pub(crate) fn router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    memberships: Arc<dyn MembershipDirectory>,
    companies: Arc<dyn CompanyDirectory>,
) -> Router {
    let _ = (pool, partners, memberships, companies);
    todo!()
}
