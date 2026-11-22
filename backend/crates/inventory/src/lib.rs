mod application;
mod enterprise;
mod infra;

use std::sync::Arc;

use axum::Router;
use shared_kernel::events::EventSubscriber;
use shared_kernel::value_objects::CompanyKind;
use sqlx::migrate::Migrator;
use sqlx::{Acquire, PgPool, Postgres};

pub use application::ports::company_directory::CompanyDirectory;
pub use application::ports::membership_directory::MembershipDirectory;
pub use application::ports::partner_directory::PartnerDirectory;
pub use application::queries::{
    BalanceKey, HarvestSummary, ProductSummary, find_balances, find_harvests, find_products,
    find_products_including_removed, owner_has_stock,
};
pub use infra::http::ApiDoc;

pub const PERMISSIONS: &[&str] = &[
    "product:create",
    "product:read",
    "product:update",
    "product:delete",
    "harvest:create",
    "harvest:read",
    "harvest:update",
    "harvest:delete",
    "movement:create",
    "movement:read",
    "stock_balance:read",
];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

pub(crate) static MIGRATOR: Migrator = sqlx::migrate!();

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    MIGRATOR.run(db).await?;
    Ok(())
}

pub fn subscribers(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
) -> Vec<Arc<dyn EventSubscriber>> {
    infra::events::subscribers(pool, partners)
}

pub fn router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    memberships: Arc<dyn MembershipDirectory>,
    companies: Arc<dyn CompanyDirectory>,
) -> Router {
    infra::http::router(pool, partners, memberships, companies)
}
