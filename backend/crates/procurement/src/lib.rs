mod application;
mod enterprise;
mod infra;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

pub use application::ports::company_directory::CompanyDirectory;
pub use application::ports::expense_payment_directory::{
    ExpensePayment, ExpensePaymentDirectory, ExpenseRef,
};
pub use application::ports::member_directory::MemberDirectory;
pub use application::ports::product_catalog::{ProductCatalog, ProductInfo};
pub use application::ports::task_directory::{TaskDirectory, TaskSummary};
pub use application::queries::purchase_request::PurchaseRequestSummary;
pub use enterprise::value_objects::expense_link::ExpenseOrigin;
pub use infra::database::export::export_company_page;
pub use infra::database::queries::find_purchase_requests;
pub use infra::database::write_idempotency::sweep_write_idempotency;
pub use infra::events::subscribers;
pub use infra::http::{ApiDoc, router};
pub use infra::quote_file_precheck;

pub const PERMISSIONS: &[&str] = &[
    "purchase_request:create",
    "purchase_request:read",
    "purchase_request:update",
    "purchase_request:delete",
    "quote:create",
    "quote:read",
    "quote:update",
    "quote:delete",
    "purchase_approval:create",
];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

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
        assert_eq!(
            PERMISSIONS,
            [
                "purchase_request:create",
                "purchase_request:read",
                "purchase_request:update",
                "purchase_request:delete",
                "quote:create",
                "quote:read",
                "quote:update",
                "quote:delete",
                "purchase_approval:create",
            ]
        );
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
    fn serves_both_company_kinds() {
        assert_eq!(
            COMPANY_KINDS,
            [CompanyKind::Farm, CompanyKind::GrainMerchant]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn migrate_keeps_its_history_in_the_procurement_schema(pool: PgPool) {
        migrate(&pool).await.unwrap();

        let table: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('procurement._sqlx_migrations')::text")
                .fetch_one(&pool)
                .await
                .unwrap();

        assert_eq!(table.as_deref(), Some("procurement._sqlx_migrations"));
    }
}
