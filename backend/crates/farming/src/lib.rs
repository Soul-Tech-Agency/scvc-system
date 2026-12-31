mod application;
mod enterprise;
mod infra;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

pub use application::ports::finance_directory::{FinanceDirectory, PlantingExpense};
pub use application::ports::grain_merchant_tickets::{
    GrainMerchantTickets, LinkedMerchant, MerchantTicket,
};
pub use application::ports::harvest_catalog::{CatalogHarvest, HarvestCatalog};
pub use application::ports::partner_directory::PartnerDirectory;
pub use application::ports::product_catalog::{CatalogProduct, ProductCatalog};
pub use application::ports::stock_directory::StockDirectory;
pub use application::queries::machine::MachineSummary;
pub use application::queries::planting::{PlantingCost, PlantingSummary, PlantingYield};
pub use infra::database::dashboard_queries::{
    find_harvested_by_month, find_planting_costs, find_planting_yields,
};
pub use infra::database::export::export_company;
pub use infra::database::payroll_queries::{PayrollField, find_field};
pub use infra::database::queries::{find_machines, find_plantings};
pub use infra::database::write_idempotency::sweep_write_idempotency;
pub use infra::events::subscribers;
pub use infra::http::{ApiDoc, Ports, router};

pub const PERMISSIONS: &[&str] = &[
    "field:create",
    "field:read",
    "field:update",
    "field:delete",
    "field_application:create",
    "field_application:read",
    "field_application:delete",
    "field_harvest:create",
    "field_harvest:read",
    "field_harvest:update",
    "field_harvest:delete",
    "field_cost:read",
];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm];

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    sqlx::migrate!().run(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Permission;
    use sqlx::PgPool;

    use super::*;

    #[test]
    fn exports_exactly_the_permissions_the_module_doc_lists() {
        assert_eq!(PERMISSIONS.len(), 12);
        for permission in PERMISSIONS {
            assert!(
                Permission::new(permission, PERMISSIONS).is_ok(),
                "{permission}"
            );
        }
    }

    #[test]
    fn serves_farms_only() {
        assert_eq!(COMPANY_KINDS, [CompanyKind::Farm]);
    }

    #[sqlx::test(migrations = false)]
    async fn migrate_keeps_its_history_in_the_farming_schema(pool: PgPool) {
        migrate(&pool).await.unwrap();

        let table: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('farming._sqlx_migrations')::text")
                .fetch_one(&pool)
                .await
                .unwrap();

        assert_eq!(table.as_deref(), Some("farming._sqlx_migrations"));
    }
}
