mod application;
mod enterprise;
mod infra;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

#[cfg(feature = "testing")]
pub use application::gateways::fakes::nfe_gateway::FakeNfeGateway;
pub use application::ports::closed_months::ClosedMonths;
pub use application::ports::company_directory::CompanyDirectory;
pub use application::ports::document_directory::{
    AttachedDocument, AttachedTitle, DocumentDirectory,
};
pub use application::ports::finance_directory::{
    FinanceDirectory, FreightInfo, FreightTerms, InstallmentInfo, MAX_MATCHES, MatchQuery,
    OperationMatch, OperationRef, PurchaseRef, SaleInfo, SaleItemInfo, TitleKind, TitleRef,
    Visibility,
};
pub use application::ports::integration_key_directory::IntegrationKeyDirectory;
pub use application::ports::member_directory::MemberDirectory;
pub use application::ports::partner_directory::{
    PartnerDirectory, PartnerDocument, PartnerInfo, PartnerRef,
};
pub use application::ports::product_catalog::{ProductCatalog, ProductInfo};
pub use application::ports::tax_rule_history::{
    ACTION_PREFIX as TAX_RULE_HISTORY_ACTION_PREFIX, ENTITY as TAX_RULE_HISTORY_ENTITY,
    TaxRuleChange, TaxRuleHistory,
};
pub use application::ports::ticket_directory::{
    TicketDirectory, TicketInfo, TicketVehicles, WeighedTicket,
};
pub use application::usecases::import::{
    IMPORT_PERMISSION, PERMISSION as INVOICE_CREATE_PERMISSION,
};
pub use enterprise::value_objects::import::is_verified;
pub use enterprise::value_objects::invoice::{IssueStatus, OperationKind};
pub use enterprise::value_objects::nfe_environment::NfeEnvironment;
pub use enterprise::value_objects::technical_supplier::{SupplierField, TechnicalSupplier};
pub use infra::assistant::{assistant_write_environment, sends_to_sefaz};
pub use infra::database::export::export_company_page;
pub use infra::database::notes_being_sent::is_note_being_sent_to;
pub use infra::database::public_queries::{
    ActiveIssuedInvoice, DuplicataRef, FiscalNoteRef, NoteForTitle, NoteOfTicket, ProfilePrint,
    active_issued_invoices_for_sales, find_fiscal_notes_by_access_key, find_note_for_title,
    find_note_of_ticket, find_note_reading, find_profile_for_print,
};
pub use infra::database::ticket_writes::invoice_ticket_key;
pub use infra::database::write_idempotency::sweep_write_idempotency;
pub use infra::events::subscribers;
pub use infra::gateways::icp_brasil_signature::{
    ALLOW_LEGACY_SHA1_CHAIN, RAIZ_V1_SHA256, signature_anchors,
};
pub use infra::http::{
    ApiDoc, invoice_tickets_router, purchase_draft_router, router, router_with_history,
};
pub use infra::jobs::{
    ChecksCursor, RETENTION_PURGE_DEFAULT, alert_expiring_certificates, check_processing_invoices,
    expand_invoice_import_zips, expire_invoice_imports, move_invoice_files,
    publish_fiscal_note_snapshots, purge_expired_fiscal_notes,
};
pub use infra::note_refusals::{refuse_bought_sale, refuse_supplies, refuse_tied_note};
pub use infra::{FiscalGateways, FiscalPorts};

pub const PERMISSIONS: &[&str] = &[
    "invoice:create",
    "invoice_import:create",
    "invoice:read",
    "invoice:update",
    "invoice:delete",
    "tax_rule:create",
    "tax_rule:read",
    "tax_rule:update",
    "tax_rule:delete",
    "tax_profile:create",
    "tax_profile:read",
    "tax_profile:update",
    "tax_profile:delete",
    "partner_tax_profile:read",
    "partner_tax_profile:update",
    "product_tax:read",
    "product_tax:update",
    "fiscal_profile:read",
];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

pub const INVOICE_TICKET_COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::GrainMerchant];

pub const PURCHASE_DRAFT_COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::GrainMerchant];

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
                "invoice:create",
                "invoice_import:create",
                "invoice:read",
                "invoice:update",
                "invoice:delete",
                "tax_rule:create",
                "tax_rule:read",
                "tax_rule:update",
                "tax_rule:delete",
                "tax_profile:create",
                "tax_profile:read",
                "tax_profile:update",
                "tax_profile:delete",
                "partner_tax_profile:read",
                "partner_tax_profile:update",
                "product_tax:read",
                "product_tax:update",
                "fiscal_profile:read",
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
    fn the_owner_granted_permissions_of_this_module_are_in_its_catalog() {
        for permission in [
            "tax_rule:create",
            "tax_rule:update",
            "tax_rule:delete",
            "fiscal_profile:read",
            "product_tax:update",
            "tax_profile:create",
            "tax_profile:update",
            "tax_profile:delete",
            "partner_tax_profile:update",
        ] {
            assert!(
                shared_kernel::value_objects::OWNER_GRANTED_PERMISSIONS.contains(&permission),
                "{permission}"
            );
            assert!(PERMISSIONS.contains(&permission), "{permission}");
        }
    }

    #[test]
    fn serves_both_company_kinds() {
        assert_eq!(
            COMPANY_KINDS,
            [CompanyKind::Farm, CompanyKind::GrainMerchant]
        );
    }

    #[test]
    fn a_notes_ticket_and_the_purchase_it_fills_serve_only_grain_merchants() {
        assert_eq!(INVOICE_TICKET_COMPANY_KINDS, [CompanyKind::GrainMerchant]);
        assert_eq!(PURCHASE_DRAFT_COMPANY_KINDS, [CompanyKind::GrainMerchant]);
    }

    #[sqlx::test(migrations = false)]
    async fn migrate_keeps_its_history_in_the_fiscal_schema(pool: PgPool) {
        migrate(&pool).await.unwrap();

        let table: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('fiscal._sqlx_migrations')::text")
                .fetch_one(&pool)
                .await
                .unwrap();

        assert_eq!(table.as_deref(), Some("fiscal._sqlx_migrations"));
    }

    #[sqlx::test(migrations = false)]
    async fn every_invoice_has_a_version_that_starts_at_zero(pool: PgPool) {
        migrate(&pool).await.unwrap();
        sqlx::query(
            "INSERT INTO fiscal.invoices
               (id, company_id, direction, kind, number, issuer_document, issuer_name,
                issued_on, total, created_at)
             VALUES ($1, $2, 'received', 'other', '1', '11222333000181', 'X', CURRENT_DATE, 0, now())",
        )
        .bind(uuid::Uuid::now_v7())
        .bind(uuid::Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();

        let versions: Vec<i64> = sqlx::query_scalar("SELECT version FROM fiscal.invoices")
            .fetch_all(&pool)
            .await
            .unwrap();

        assert_eq!(versions, [0]);
    }
}
