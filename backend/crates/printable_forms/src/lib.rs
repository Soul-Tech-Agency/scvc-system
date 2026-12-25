#[cfg_attr(not(test), expect(dead_code))]
mod application;
#[cfg_attr(not(test), expect(dead_code))]
mod enterprise;
#[cfg_attr(not(test), expect(dead_code))]
mod infra;

use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use shared_kernel::typeset::Typesetter;
use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, PgPool, Postgres};

use application::usecases::check::{CheckRequest, CheckTemplatesUseCase};
use infra::database::check_repository::PgCheckRepository;
use infra::render::check::TypesetCheckRenderer;

pub use application::ports::company_directory::CompanyDirectory;
pub use application::ports::member_names::MemberNames;
pub use application::ports::pdf_store::{PdfStore, StoredPdf};
pub use application::ports::print_sources::{
    CompanyPrintSource, ContractPick, ContractPicker, ContractPrintSource, PartnerPrintSource,
};
pub use enterprise::value_objects::print_sources::{
    Brokerage, Commission, CompanyPrint, ContractKind, ContractPrint, FiscalPrint, PartnerPrint,
    PaymentModality, Pricing,
};
pub use infra::database::export::export_company_page;
pub use infra::events::subscribers;
pub use infra::http::{ApiDoc, PrintableFormsPorts, router};
pub use infra::render::attempts::track_renders;

pub const PERMISSIONS: &[&str] = &[
    "printable_form_template:manage",
    "printable_form:issue",
    "printable_form:read",
];

pub const RECORD_PERMISSIONS: &[&str] = &[
    enterprise::services::record_permissions::CONTRACT_READ,
    enterprise::services::record_permissions::PARTNER_READ,
];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    sqlx::migrate!().run(db).await?;
    Ok(())
}

pub async fn check_published_templates(
    pool: PgPool,
    typesetter: Typesetter,
    pdfs: Option<Arc<dyn PdfStore>>,
    until: DateTime<Utc>,
    report: &mut (dyn FnMut(String) + Send),
) -> Result<bool, UseCaseError> {
    CheckTemplatesUseCase::new(
        Arc::new(PgCheckRepository::new(pool)),
        Arc::new(TypesetCheckRenderer::new(typesetter)),
        pdfs,
    )
    .handle(CheckRequest { until }, report)
    .await
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Permission;

    use super::*;

    #[test]
    fn exports_the_permissions_to_manage_issue_and_read() {
        assert_eq!(
            PERMISSIONS,
            [
                "printable_form_template:manage",
                "printable_form:issue",
                "printable_form:read",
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
    fn serves_farms_and_grain_merchants() {
        assert_eq!(
            COMPANY_KINDS,
            [CompanyKind::Farm, CompanyKind::GrainMerchant]
        );
    }
}
