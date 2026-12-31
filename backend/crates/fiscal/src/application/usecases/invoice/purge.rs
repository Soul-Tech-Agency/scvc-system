use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, invoice_json, retained_message, today_brasilia};
use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
use crate::application::usecases::rule;
use crate::enterprise::entities::invoice::Invoice;
use shared_kernel::retention::retained_until;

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

        if invoice.is_received() {
            let until = retained_until(invoice.issued_on());
            if until >= today_brasilia() {
                return Err(rule("invoice_retained", &retained_message(until)));
            }
        }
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
    use crate::application::usecases::fixtures::{date, member, owner, received, received_data};
    use crate::application::usecases::invoice::issue::tests::{Options, ids, world};
    use crate::application::usecases::invoice::issue::{IssueInvoiceRequest, IssueInvoiceUseCase};

    #[tokio::test]
    async fn a_received_note_within_its_retention_is_never_purged_by_hand() {
        let company_id = Uuid::now_v7();
        let mut invoice = received(company_id, None);
        invoice.remove().unwrap();
        let invoices = Arc::new(FakeInvoiceRepository::with(vec![invoice.clone()]));
        let until = shared_kernel::retention::retained_until(invoice.issued_on());

        let refused = PurgeInvoiceUseCase::new(invoices.clone())
            .handle(&owner(company_id), PurgeInvoiceRequest { id: invoice.id() })
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Rule { code: "invoice_retained", message }))
                if message == format!(
                    "Esta nota fica guardada até {} (prazo de guarda). Ela já está removida das telas.",
                    until.format("%d/%m/%Y")
                )
        ));
        assert!(invoices.stored(invoice.id()).is_some());
    }

    #[tokio::test]
    async fn the_owner_deletes_a_received_note_for_good_once_its_retention_ended() {
        let company_id = Uuid::now_v7();
        let mut data = received_data(1);
        data.issued_on = date("2019-01-10");
        let mut invoice = Invoice::received(company_id, data, None).unwrap();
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
                    recipient_document_id: None,
                    additional_info: None,
                    document_sha256: None,
                    vehicles: Vec::new(),
                    confirm_second_note: false,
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
