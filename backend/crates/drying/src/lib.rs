mod application;
mod enterprise;
mod infra;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

pub use application::ports::finance_directory::{FinanceCategory, FinanceDirectory};
pub use application::ports::product_catalog::{CatalogProduct, ProductCatalog};
pub use application::ports::ticket_directory::{InboundTotal, TicketDirectory};
pub use infra::database::export::export_company;
pub use infra::events::subscribers;
pub use infra::http::{ApiDoc, router};

pub const PERMISSIONS: &[&str] = &["drying_cost:read", "drying_cost:update"];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::GrainMerchant];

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
    fn exports_the_permissions_of_the_first_slice() {
        assert_eq!(PERMISSIONS, ["drying_cost:read", "drying_cost:update"]);
    }

    #[test]
    fn every_exported_permission_is_valid_in_its_own_catalog() {
        for permission in PERMISSIONS {
            assert!(
                Permission::new(permission, PERMISSIONS).is_ok(),
                "{permission}"
            );
        }
    }

    #[test]
    fn serves_only_grain_merchants() {
        assert_eq!(COMPANY_KINDS, [CompanyKind::GrainMerchant]);
    }

    #[sqlx::test(migrations = false)]
    async fn migrate_keeps_its_history_in_the_drying_schema(pool: PgPool) {
        migrate(&pool).await.unwrap();

        let table: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('drying._sqlx_migrations')::text")
                .fetch_one(&pool)
                .await
                .unwrap();

        assert_eq!(table.as_deref(), Some("drying._sqlx_migrations"));
    }

    #[sqlx::test(migrations = false)]
    async fn the_down_migration_drops_what_the_up_one_creates(pool: PgPool) {
        migrate(&pool).await.unwrap();

        sqlx::raw_sql(include_str!(
            "../migrations/20261025160000_create_drying_cost_items.down.sql"
        ))
        .execute(&pool)
        .await
        .unwrap();

        let tables: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM information_schema.tables
             WHERE table_schema = 'drying' AND table_name <> '_sqlx_migrations'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(tables, 0);
    }
}
