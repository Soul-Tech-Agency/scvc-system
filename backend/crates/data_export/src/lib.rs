mod application;
mod enterprise;
mod infra;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

pub use application::gateways::file_storage::{ByteStream, FileStorage, StoredFile};
pub use application::ports::company_data_source::{CompanyDataSource, ExportBatch, FIRST_PAGE};
pub use application::ports::company_directory::CompanyDirectory;
pub use infra::events::subscribers;
pub use infra::gateways::s3::{S3FileStorage, S3Settings};
pub use infra::http::{ApiDoc, router};
pub use infra::jobs::{build_company_exports, expire_company_exports};

pub const PERMISSIONS: &[&str] = &[];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    sqlx::migrate!().run(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;

    #[test]
    fn exports_no_permissions() {
        assert!(PERMISSIONS.is_empty());
    }

    #[test]
    fn serves_both_company_kinds() {
        assert_eq!(
            COMPANY_KINDS,
            [CompanyKind::Farm, CompanyKind::GrainMerchant]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn migrate_keeps_its_history_in_the_data_export_schema(pool: PgPool) {
        migrate(&pool).await.unwrap();

        let table: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('data_export._sqlx_migrations')::text")
                .fetch_one(&pool)
                .await
                .unwrap();

        assert_eq!(table.as_deref(), Some("data_export._sqlx_migrations"));
    }
}
