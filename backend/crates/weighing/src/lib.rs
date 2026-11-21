mod application;
mod enterprise;
mod infra;

use std::sync::Arc;

use axum::Router;
use shared_kernel::events::EventSubscriber;
use shared_kernel::value_objects::CompanyKind;
use sqlx::migrate::Migrator;
use sqlx::{Acquire, PgPool, Postgres};

pub use application::ports::harvest_catalog::HarvestCatalog;
pub use application::ports::membership_directory::MembershipDirectory;
pub use application::ports::partner_directory::PartnerDirectory;
pub use application::ports::product_catalog::{CatalogProduct, ProductCatalog};
pub use application::queries::{TicketSummary, find_tickets};
pub use application::usecases::alert::awaiting::{
    AlertAwaitingTicketsRequest, AlertAwaitingTicketsResponse, AlertAwaitingTicketsUseCase,
};
pub use application::usecases::stock::request::{
    RequestTicketStockRequest, RequestTicketStockResponse, RequestTicketStockUseCase,
};
pub use infra::http::ApiDoc;

pub const PERMISSIONS: &[&str] = &[
    "scale:create",
    "scale:read",
    "scale:update",
    "scale:delete",
    "ticket:create",
    "ticket:read",
    "ticket:update",
    "ticket:delete",
    "participant_alias:read",
    "participant_alias:update",
    "product_alias:read",
    "product_alias:update",
    "discount_alias:read",
];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::GrainMerchant];

pub(crate) static MIGRATOR: Migrator = sqlx::migrate!();

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    MIGRATOR.run(db).await?;
    Ok(())
}

pub fn router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    products: Arc<dyn ProductCatalog>,
    memberships: Arc<dyn MembershipDirectory>,
    harvests: Arc<dyn HarvestCatalog>,
) -> Router {
    infra::http::router(pool, partners, products, memberships, harvests)
}

pub fn subscribers(pool: PgPool) -> Vec<Arc<dyn EventSubscriber>> {
    infra::events::subscribers(pool)
}

pub fn request_ticket_stock_usecase(pool: PgPool) -> RequestTicketStockUseCase {
    RequestTicketStockUseCase::new(Arc::new(infra::database::PgTicketRepository::new(pool)))
}

pub fn alert_awaiting_tickets_usecase(pool: PgPool) -> AlertAwaitingTicketsUseCase {
    AlertAwaitingTicketsUseCase::new(Arc::new(infra::database::PgTicketRepository::new(pool)))
}
