use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, invoice_json};
use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
use crate::enterprise::entities::invoice::Invoice;

pub struct PurgeInvoiceRequest {
    pub id: Uuid,
}

pub struct PurgeInvoiceResponse {
    pub data: Invoice,
}

pub struct PurgeInvoiceUseCase {
    invoice_repository: Arc<dyn InvoiceRepository>,
}

impl PurgeInvoiceUseCase {
    pub fn new(invoice_repository: Arc<dyn InvoiceRepository>) -> Self {
        Self { invoice_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeInvoiceRequest,
    ) -> Result<PurgeInvoiceResponse, UseCaseError> {
        actor.require_owner()?;

        let invoice = self
            .invoice_repository
            .find_any(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("invoice"))?;
        invoice.require_received()?;

        let action = ActionPerformed::new(actor, "fiscal.invoice.purge", "invoice", invoice.id())
            .before(invoice_json(&invoice))
            .personal_fields(PERSONAL_FIELDS);
        self.invoice_repository.purge(&invoice, &action).await?;

        Ok(PurgeInvoiceResponse { data: invoice })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::usecases::fixtures::{member, owner, received};
    use crate::application::usecases::invoice::issue::tests::{Options, ids, world};
    use crate::application::usecases::invoice::issue::{IssueInvoiceRequest, IssueInvoiceUseCase};

    #[tokio::test]
    async fn the_owner_deletes_a_received_note_for_good_removed_or_not() {
        let company_id = Uuid::now_v7();
        let mut invoice = received(company_id, None);
        invoice.remove().unwrap();
        let invoices = Arc::new(FakeInvoiceRepository::with(vec![invoice.clone()]));

        let purged = PurgeInvoiceUseCase::new(invoices.clone())
            .handle(&owner(company_id), PurgeInvoiceRequest { id: invoice.id() })
            .await
            .unwrap()
            .data;

        assert_eq!(purged.id(), invoice.id());
        assert!(invoices.stored(invoice.id()).is_none());
        let action = &invoices.actions()[0];
        assert_eq!(action.action, "fiscal.invoice.purge");
        assert!(action.after.is_none());
    }

    #[tokio::test]
    async fn an_issued_note_is_never_purged() {
        let world = world(ids(), |_| Options::default());
        let issued = IssueInvoiceUseCase::new(world.deps.clone())
            .handle(
                &member(world.company_id, &["invoice:create"]),
                IssueInvoiceRequest {
                    sale_id: world.sale_id,
                    additional_info: None,
                    document_sha256: None,
                },
            )
            .await
            .unwrap()
            .data;

        assert!(matches!(
            PurgeInvoiceUseCase::new(world.deps.invoices.clone())
                .handle(
                    &owner(world.company_id),
                    PurgeInvoiceRequest { id: issued.id() }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "invoice_issued",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn only_the_owner_purges() {
        let company_id = Uuid::now_v7();
        let invoice = received(company_id, None);

        assert!(matches!(
            PurgeInvoiceUseCase::new(Arc::new(FakeInvoiceRepository::with(vec![invoice.clone()])))
                .handle(
                    &member(company_id, &["invoice:delete"]),
                    PurgeInvoiceRequest { id: invoice.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
    }
}
