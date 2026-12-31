use shared_kernel::nfe::{ChainTrust, CompanyRole, Duplicatas, SignatureProblem, SignatureVerdict};
use sqlx::PgPool;

use super::testing::migrate;
use crate::application::usecases::import::analysis::{duplicatas_state, role_text};
use crate::enterprise::value_objects::correction_status::CorrectionStatus;
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::fiscal_operation::FiscalOperation;
use crate::enterprise::value_objects::import::{
    CreatorKind, ImportMedia, ImportStatus, ResultCode, RowStatus,
};
use crate::enterprise::value_objects::invoice::{
    FileKind, InvoiceDirection, InvoiceKind, IssueStatus, OperationKind, SefazStep,
};
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::system_tax_profile::SystemTaxProfile;
use crate::enterprise::value_objects::tax_regime::TaxRegime;
use crate::enterprise::value_objects::vehicle::VehicleRole;

include!("../../../../shared_kernel/testing/stored_values.rs");

#[sqlx::test(migrations = false)]
async fn every_value_the_code_writes_passes_its_check(pool: PgPool) {
    migrate(&pool).await;
    let mut stored = StoredValues::new(pool);
    stored
        .column(
            "fiscal.customer_tax_profiles.system_key",
            all!(SystemTaxProfile),
        )
        .await;
    stored
        .column("fiscal.invoice_corrections.status", all!(CorrectionStatus))
        .await;
    stored
        .column("fiscal.invoice_files.kind", all!(FileKind))
        .await;
    stored
        .column("fiscal.invoice_import_files.media", all!(ImportMedia))
        .await;
    stored
        .column("fiscal.invoice_import_files.result_code", all!(ResultCode))
        .await;
    stored
        .column("fiscal.invoice_import_files.status", all!(RowStatus))
        .await;
    stored
        .column(
            "fiscal.invoice_import_idempotency.caller_kind",
            all!(CreatorKind),
        )
        .await;
    stored
        .column(
            "fiscal.invoice_imports.confirmed_by_kind",
            all!(CreatorKind),
        )
        .await;
    stored
        .column("fiscal.invoice_imports.created_by_kind", all!(CreatorKind))
        .await;
    stored
        .column("fiscal.invoice_imports.status", all!(ImportStatus))
        .await;
    stored
        .column("fiscal.invoice_operations.operation", all!(OperationKind))
        .await;
    stored
        .column("fiscal.invoice_vehicles.role", all!(VehicleRole))
        .await;
    stored
        .column("fiscal.invoices.direction", all!(InvoiceDirection))
        .await;
    stored
        .column("fiscal.invoices.environment", all!(NfeEnvironment))
        .await;
    stored
        .column("fiscal.invoices.kind", all!(InvoiceKind))
        .await;
    stored
        .column("fiscal.issued_invoices.environment", all!(NfeEnvironment))
        .await;
    stored
        .column("fiscal.issued_invoices.status", all!(IssueStatus))
        .await;
    stored
        .column("fiscal.number_voidings.environment", all!(NfeEnvironment))
        .await;
    stored
        .column("fiscal.number_voidings.status", all!(CorrectionStatus))
        .await;
    stored
        .column("fiscal.profiles.environment", all!(NfeEnvironment))
        .await;
    stored
        .column("fiscal.profiles.tax_regime", all!(TaxRegime))
        .await;
    stored
        .column("fiscal.sefaz_answers.step", all!(SefazStep))
        .await;
    stored
        .column("fiscal.tax_rules.destination", all!(Destination))
        .await;
    stored
        .column("fiscal.tax_rules.operation", all!(FiscalOperation))
        .await;
    let answers = IssueStatus::ALL.iter().filter(|status| match status {
        IssueStatus::Processing
        | IssueStatus::Authorized
        | IssueStatus::Rejected
        | IssueStatus::Denied
        | IssueStatus::Canceled => true,
        IssueStatus::Voided => false,
    });
    stored
        .column(
            "fiscal.sefaz_answers.result",
            answers.map(|status| status.as_str()),
        )
        .await;
    stored
        .column(
            "fiscal.received_invoice_details.company_role",
            variants!(CompanyRole: Recipient, Issuer).map(role_text),
        )
        .await;
    stored
        .column(
            "fiscal.received_invoice_details.duplicatas",
            variants!(Duplicatas: None, Read(Vec::new()), Unreadable)
                .iter()
                .map(duplicatas_state),
        )
        .await;
    let verdicts = variants!(ChainTrust: Checked, Legacy, Unchecked)
        .map(|chain| chain.code())
        .into_iter()
        .chain(
            SignatureProblem::ALL
                .iter()
                .map(|problem| SignatureVerdict::Invalid(*problem).stored()),
        )
        .chain([SignatureVerdict::Absent.stored()]);
    stored
        .column("fiscal.received_invoice_details.signature", verdicts)
        .await;
    stored
        .column(
            "fiscal.received_invoice_details.signature_problem",
            SignatureProblem::ALL.iter().map(|problem| problem.code()),
        )
        .await;
    stored
        .column(
            "fiscal.received_invoice_details.source",
            ["xml", "pdf_typed"],
        )
        .await;
    stored
        .column(
            "fiscal.pending_object_deletions.reason",
            ["replace", "retention", "owner_purge", "batch_expiry"],
        )
        .await;
    stored
        .column(
            "fiscal.write_idempotency.caller_kind",
            ["user", "integration"],
        )
        .await;
    stored.assert();
}
