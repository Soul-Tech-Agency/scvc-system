mod application;
mod enterprise;
mod infra;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

pub use infra::events::subscribers;
pub use infra::http::{ApiDoc, router};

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
    fn serves_only_grain_merchants() {
        assert_eq!(COMPANY_KINDS, [CompanyKind::GrainMerchant]);
    }

    #[sqlx::test(migrations = false)]
    async fn migrate_keeps_its_history_in_the_weighing_schema(pool: PgPool) {
        migrate(&pool).await.unwrap();

        let table: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('weighing._sqlx_migrations')::text")
                .fetch_one(&pool)
                .await
                .unwrap();

        assert_eq!(table.as_deref(), Some("weighing._sqlx_migrations"));
    }
}
