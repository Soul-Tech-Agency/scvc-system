mod application;
mod enterprise;
mod infra;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

pub use application::ports::employee_directory::EmployeeDirectory;
pub use application::ports::employee_history::EmployeeHistory;
pub use application::ports::finance_directory::{FinanceDirectory, PartnerOpenItems};
pub use application::ports::fiscal_note_directory::FiscalNoteDirectory;
pub use application::ports::partner_purge_guard::PartnerPurgeGuard;
pub use application::ports::payment_account_change_directory::{
    PAYMENT_ACCOUNT_REGISTER_ACTION, PAYMENT_ACCOUNT_UPDATE_ACTION, PaymentAccountChange,
    PaymentAccountChangeDirectory,
};
pub use application::ports::stock_directory::StockDirectory;
pub use application::queries::company::{AssistantCompany, CompanyLinkSummary, CompanySummary};
pub use application::queries::member::{
    MemberContact, MemberName, MemberPerson, MembershipSummary,
};
pub use application::queries::partner::{
    EmployeePartner, FiscalDocument, PartnerDetails, PartnerDocument, PartnerPrint, PartnerRef,
    PartnerSummary,
};
pub use application::queries::payment_account::PaymentAccountSummary;
pub use application::queries::user::{UserContact, UserSummary};
pub use enterprise::value_objects::contact::Contact;
pub use enterprise::value_objects::payment_account::method::PaymentMethod;
pub use infra::database::export::export_company;
pub use infra::database::queries::{
    count_owners, find_assistant_companies, find_companies, find_company_document,
    find_company_links_of_farm, find_current_member_ids, find_current_member_names,
    find_employee_partners, find_fiscal_documents, find_member_contacts, find_member_people,
    find_membership, find_owner_contacts, find_partner_details, find_partner_documents,
    find_partner_namesakes, find_partners, find_partners_by_document, find_partners_for_print,
    find_primary_payment_accounts, find_removed_employee_documents, find_user_by_contact,
    find_user_contacts, search_partner_ids,
};
pub use infra::database::write_idempotency::sweep_write_idempotency;
pub use infra::events::subscribers;
pub use infra::http::{ApiDoc, router};
pub use infra::jobs::{purge_unconfirmed_users, start_scheduled_company_purges};

pub const PERMISSIONS: &[&str] = &[
    "company:update",
    "member:create",
    "member:read",
    "member:update",
    "member:delete",
    "partner:create",
    "partner:read",
    "partner:update",
    "partner:delete",
    "partner_payment_account:create",
    "partner_payment_account:read",
    "partner_payment_account:update",
    "partner_payment_account:delete",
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
                "company:update",
                "member:create",
                "member:read",
                "member:update",
                "member:delete",
                "partner:create",
                "partner:read",
                "partner:update",
                "partner:delete",
                "partner_payment_account:create",
                "partner_payment_account:read",
                "partner_payment_account:update",
                "partner_payment_account:delete",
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
    fn no_permission_covers_a_purge_or_a_company_removal() {
        assert!(
            PERMISSIONS
                .iter()
                .all(|permission| !permission.contains("purge") && *permission != "company:delete")
        );
    }

    #[test]
    fn serves_both_company_kinds() {
        assert_eq!(
            COMPANY_KINDS,
            [CompanyKind::Farm, CompanyKind::GrainMerchant]
        );
    }
}
