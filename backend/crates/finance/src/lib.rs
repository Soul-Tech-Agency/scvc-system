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
pub use application::ports::partner_directory::PartnerDirectory;
pub use application::ports::product_catalog::{CatalogProduct, ProductCatalog};
pub use application::ports::stock_directory::StockDirectory;
pub use application::ports::ticket_directory::{TicketDirectory, TicketInfo};
pub use infra::http::ApiDoc;

pub const PERMISSIONS: &[&str] = &[
    "account:create",
    "account:read",
    "account:update",
    "account:delete",
    "transaction:create",
    "transaction:read",
    "transaction:delete",
    "title:create",
    "title:read",
    "title:update",
    "title:delete",
    "settlement:create",
    "settlement:read",
    "settlement:delete",
    "purchase:create",
    "purchase:read",
    "purchase:update",
    "sale:read",
    "sale:update",
    "board_price:create",
    "board_price:read",
    "board_price:delete",
    "freight:create",
    "freight:read",
    "freight:update",
    "freight:delete",
    "withdrawal:read",
    "withdrawal:update",
    "input_purchase:create",
    "input_purchase:read",
    "category:create",
    "category:read",
    "category:update",
    "category:delete",
    "finance_report:read",
];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

#[derive(Clone)]
pub struct FinancePorts {
    pub partners: Arc<dyn PartnerDirectory>,
    pub products: Arc<dyn ProductCatalog>,
    pub tickets: Arc<dyn TicketDirectory>,
    pub harvests: Arc<dyn HarvestCatalog>,
    pub stock: Arc<dyn StockDirectory>,
}

pub(crate) static MIGRATOR: Migrator = sqlx::migrate!();

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    MIGRATOR.run(db).await?;
    Ok(())
}

pub fn router(pool: PgPool, ports: FinancePorts) -> Router {
    infra::http::router(pool, ports)
}

pub fn subscribers(pool: PgPool, ports: FinancePorts) -> Vec<Arc<dyn EventSubscriber>> {
    infra::events::subscribers(pool, ports)
}
