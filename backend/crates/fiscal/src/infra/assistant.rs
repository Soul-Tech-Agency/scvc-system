use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::fiscal_profile_repository::FiscalProfileRepository;
use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::infra::database::fiscal_profile_repository::PgFiscalProfileRepository;
use crate::infra::database::invoice_repository::PgInvoiceRepository;

pub const ISSUE: &str = "fiscal_invoice_issue";
pub const RETRY: &str = "fiscal_invoice_retry";
pub const CANCEL: &str = "fiscal_invoice_cancel";
pub const CORRECT: &str = "fiscal_invoice_correct";
pub const VOID_NUMBERS: &str = "fiscal_number_void";

pub fn sends_to_sefaz(operation_id: &str) -> bool {
    matches!(
        operation_id,
        ISSUE | RETRY | CANCEL | CORRECT | VOID_NUMBERS
    )
}

/// The environment an assistant's NF-e write would go to: the profile's for an
/// issue or a voiding of numbers, the note's own for a retry, a cancel or a correction letter. `None` when it can't be told
/// (no profile, no note, another operation), which the caller treats as not
/// homologation.
pub async fn assistant_write_environment(
    pool: &PgPool,
    company_id: Uuid,
    operation_id: &str,
    invoice_id: Option<Uuid>,
) -> Result<Option<NfeEnvironment>, shared_kernel::RepositoryError> {
    match operation_id {
        ISSUE | VOID_NUMBERS => Ok(PgFiscalProfileRepository::new(pool.clone())
            .find(company_id)
            .await?
            .map(|profile| profile.environment())),
        RETRY | CANCEL | CORRECT => {
            let Some(invoice_id) = invoice_id else {
                return Ok(None);
            };
            Ok(PgInvoiceRepository::new(pool.clone())
                .find_by_id(company_id, invoice_id)
                .await?
                .and_then(|invoice| invoice.issue().map(|issue| issue.environment)))
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::database::testing::migrate;

    #[sqlx::test(migrations = false)]
    async fn without_a_profile_or_a_note_the_environment_is_unknown(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();

        for operation in [ISSUE, VOID_NUMBERS] {
            assert_eq!(
                assistant_write_environment(&pool, company, operation, None)
                    .await
                    .unwrap(),
                None
            );
        }
        for operation in [RETRY, CANCEL, CORRECT] {
            assert_eq!(
                assistant_write_environment(&pool, company, operation, Some(Uuid::now_v7()))
                    .await
                    .unwrap(),
                None
            );
            assert_eq!(
                assistant_write_environment(&pool, company, operation, None)
                    .await
                    .unwrap(),
                None
            );
        }
        assert_eq!(
            assistant_write_environment(&pool, company, "fiscal_invoice_update", None)
                .await
                .unwrap(),
            None
        );
        assert!(sends_to_sefaz(ISSUE) && sends_to_sefaz(RETRY) && sends_to_sefaz(CANCEL));
        assert!(sends_to_sefaz(CORRECT) && !sends_to_sefaz("fiscal_invoice_correct_preview"));
        assert!(sends_to_sefaz(VOID_NUMBERS) && !sends_to_sefaz("fiscal_number_void_preview"));
        assert!(!sends_to_sefaz("fiscal_invoice_issue_preview"));
    }
}
