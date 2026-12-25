mod application;
mod enterprise;
mod infra;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

pub use application::gateways::client_metadata::{ClientMetadata, ClientMetadataGateway};
pub use application::ports::assistant_companies::{
    AssistantCompany, AssistantCompanyDirectory, AssistantCompanyName,
};
pub use application::ports::user_directory::{DirectoryUser, UserDirectory};
pub use application::queries::assistant::{AssistantTokenCompany, AssistantTokenIdentity};
pub use application::queries::integration_key::{IntegrationKeySummary, KeyIdentity};
pub use application::queries::session::SessionIdentity;
pub use application::usecases::assistant::claim_confirmed_item::{ConfirmedItem, ItemRun};
pub use enterprise::entities::assistant_confirmation::MAX_ITEMS as ASSISTANT_CONFIRMATION_MAX_ITEMS;
pub use enterprise::entities::assistant_connection::{
    CompanyRemoval as AssistantCompanyRemoval,
    CompanyRemovalReason as AssistantCompanyRemovalReason,
};
pub use enterprise::value_objects::assistant_scope::NEVER_GRANTED as ASSISTANT_NEVER_GRANTED;
pub use enterprise::value_objects::contact::Contact;
pub use enterprise::value_objects::login_code::code_secret::CodeSecret;
pub use infra::confirmations::{
    CONFIRMATION_HEADER, CONFIRMATIONS_PATH, claim_confirmed_item, finish_confirmed_item,
    holds_confirmation,
};
pub use infra::database::queries::{
    authenticate_assistant_token, authenticate_key, authenticate_session, find_integration_keys,
    is_integration_key_active, record_assistant_company_use,
};
pub use infra::events::subscribers;
pub use infra::gateways::client_metadata::HttpClientMetadataGateway;
pub use infra::http::ApprovalRequired;
pub use infra::http::{ApiDoc, ClientIp, CurrentSession, assistant_router, router};
pub use infra::jobs::{clean_up, remove_assistant_connection_company};
pub use infra::{AssistantSettings, Settings};

pub fn assistant_scope_permissions() -> Vec<(&'static str, &'static [&'static str])> {
    enterprise::value_objects::assistant_scope::AssistantScope::ALL
        .iter()
        .map(|scope| (scope.as_str(), scope.permissions()))
        .collect()
}

pub fn assistant_scope_follows_the_member(scope: &str) -> bool {
    enterprise::value_objects::assistant_scope::AssistantScope::parse(scope)
        .is_ok_and(|scope| scope.follows_the_member())
}

pub const PERMISSIONS: &[&str] = &[
    "integration_key:create",
    "integration_key:read",
    "integration_key:update",
    "integration_key:delete",
];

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
        assert_eq!(
            PERMISSIONS,
            [
                "integration_key:create",
                "integration_key:read",
                "integration_key:update",
                "integration_key:delete",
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
}
