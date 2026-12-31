use shared_kernel::value_objects::{Channel, CompanyKind};
use sqlx::PgPool;

use super::testing::migrate;
use crate::enterprise::value_objects::company_purge_request::status::CompanyPurgeStatus;
use crate::enterprise::value_objects::member::role::Role;
use crate::enterprise::value_objects::partner::person_kind::PersonKind;
use crate::enterprise::value_objects::payment_account::bank_account::BankAccountKind;
use crate::enterprise::value_objects::payment_account::method::PaymentMethod;
use crate::enterprise::value_objects::payment_account::pix_key::PixKeyType;

include!("../../../../shared_kernel/testing/stored_values.rs");

#[sqlx::test(migrations = false)]
async fn every_value_the_code_writes_passes_its_check(pool: PgPool) {
    migrate(&pool).await;
    let mut stored = StoredValues::new(pool);
    stored
        .column("party.companies.kind", all!(CompanyKind))
        .await;
    stored
        .column("party.company_purge_requests.channel", all!(Channel))
        .await;
    stored
        .column("party.contact_changes.channel", all!(Channel))
        .await;
    stored
        .column("party.users.confirmation_channel", all!(Channel))
        .await;
    stored
        .column(
            "party.company_purge_requests.status",
            variants!(CompanyPurgeStatus: AwaitingCode, Scheduled, Canceled, Exporting)
                .map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "party.members.role",
            variants!(Role: Owner, Restricted).map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "party.partner_payment_accounts.account_kind",
            variants!(BankAccountKind: Checking, Savings).map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "party.partner_payment_accounts.method",
            variants!(PaymentMethod: Pix, BankAccount, Boleto, Check, Cash)
                .map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "party.partner_payment_accounts.pix_key_type",
            variants!(PixKeyType: Document, Phone, Email, Random).map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "party.partners.person_kind",
            variants!(PersonKind: Individual, Company).map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "party.write_idempotency.caller_kind",
            ["user", "integration"],
        )
        .await;
    stored.assert();
}
