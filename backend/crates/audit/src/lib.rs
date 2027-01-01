mod application;
mod enterprise;
mod infra;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

pub use application::ports::actor_directory::ActorDirectory;
pub use application::ports::pay_directory::PayDirectory;
pub use infra::database::entity_changes::{
    EntityChange, LatestChange, changes_by_others, entity_changes, latest_changes_by_author,
};
pub use infra::database::export::{count_export_rows, export_company, export_company_page};
pub use infra::events::subscribers;
pub use infra::http::{ApiDoc, router};
pub use infra::jobs::ensure_partitions;

pub const PERMISSIONS: &[&str] = &["request_record:read", "change_record:read"];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    sqlx::migrate!().run(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Permission;

    use super::*;

    #[test]
    fn exports_exactly_the_permissions_the_module_doc_lists() {
        assert_eq!(PERMISSIONS, ["request_record:read", "change_record:read"]);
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
}
