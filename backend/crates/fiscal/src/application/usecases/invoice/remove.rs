use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::payroll::ensure_visible;
use super::{PERSONAL_FIELDS, invoice_json};
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::value_objects::invoice::InvoiceOperation;

pub struct RemoveInvoiceRequest {
    pub id: Uuid,
}

pub struct RemoveInvoiceResponse {
    pub data: Invoice,
}

/// Removes a received note, which keeps only the link to its purchase: while that one isn't
/// canceled, the note comes back tied to it (#154, AC-47).
pub struct RemoveInvoiceUseCase {
    invoice_repository: Arc<dyn InvoiceRepository>,
    finance: Arc<dyn FinanceDirectory>,
}

impl RemoveInvoiceUseCase {
    pub fn new(
        invoice_repository: Arc<dyn InvoiceRepository>,
        finance: Arc<dyn FinanceDirectory>,
    ) -> Self {
        Self {
            invoice_repository,
            finance,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveInvoiceRequest,
    ) -> Result<RemoveInvoiceResponse, UseCaseError> {
        actor.require("invoice:delete")?;

        let mut invoice = self
            .invoice_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("invoice"))?;
        ensure_visible(self.finance.as_ref(), actor, &invoice).await?;
        let before = invoice_json(&invoice);
        invoice.remove()?;
        if !matches!(invoice.operation(), Some(InvoiceOperation::Purchase(_))) {
            invoice.link(None)?;
        }

        let action = ActionPerformed::new(actor, "fiscal.invoice.remove", "invoice", invoice.id())
            .before(before)
            .after(invoice_json(&invoice))
            .personal_fields(PERSONAL_FIELDS);
        self.invoice_repository
            .save(&invoice, None, &[], &action)
            .await?;

        Ok(RemoveInvoiceResponse { data: invoice })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use shared_kernel::value_objects::PAYROLL_READ;

    use super::*;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::usecases::fixtures::{member, received};
    use crate::application::usecases::invoice::issue::tests::{Options, ids, world};
    use crate::application::usecases::invoice::issue::{IssueInvoiceRequest, IssueInvoiceUseCase};

    fn removal(invoices: Arc<dyn InvoiceRepository>) -> RemoveInvoiceUseCase {
        RemoveInvoiceUseCase::new(invoices, Arc::new(FakeFinanceDirectory::default()))
    }

    #[tokio::test]
    async fn removes_a_received_note() {
        let company_id = Uuid::now_v7();
        let invoice = received(company_id, None);
        let invoices = Arc::new(FakeInvoiceRepository::with(vec![invoice.clone()]));

        let removed = removal(invoices.clone())
            .handle(
                &member(company_id, &["invoice:delete"]),
                RemoveInvoiceRequest { id: invoice.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(removed.is_removed());
        assert!(invoices.stored(invoice.id()).unwrap().is_removed());
        assert_eq!(invoices.actions()[0].action, "fiscal.invoice.remove");
    }

    #[tokio::test]
    async fn a_removed_note_keeps_only_the_link_to_its_purchase() {
        let company_id = Uuid::now_v7();
        let id = Uuid::now_v7();
        for (operation, kept) in [
            (InvoiceOperation::Purchase(id), true),
            (InvoiceOperation::Title(id), false),
            (InvoiceOperation::Sale(id), false),
            (InvoiceOperation::Freight(id), false),
            (InvoiceOperation::InputPurchase(id), false),
        ] {
            let invoice = received(company_id, Some(operation));
            let invoices = Arc::new(FakeInvoiceRepository::with(vec![invoice.clone()]));

            removal(invoices.clone())
                .handle(
                    &member(company_id, &["invoice:delete"]),
                    RemoveInvoiceRequest { id: invoice.id() },
                )
                .await
                .unwrap();

            let removed = invoices.stored(invoice.id()).unwrap();
            assert_eq!(
                removed.operation(),
                kept.then_some(operation),
                "{operation:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_note_tied_to_a_payroll_bill_is_not_found_by_who_cannot_read_payroll() {
        let (company_id, bill) = (Uuid::now_v7(), Uuid::now_v7());
        let note = received(company_id, Some(InvoiceOperation::Title(bill)));
        let invoices = Arc::new(FakeInvoiceRepository::with(vec![note.clone()]));
        let finance = FakeFinanceDirectory::default().with_payroll_title(company_id, bill);
        let usecase = RemoveInvoiceUseCase::new(invoices.clone(), Arc::new(finance));
        let request = || RemoveInvoiceRequest { id: note.id() };

        let refused = usecase
            .handle(&member(company_id, &["invoice:delete"]), request())
            .await;

        assert!(matches!(refused, Err(UseCaseError::NotFound("invoice"))));
        assert_eq!(invoices.stored(note.id()), Some(note.clone()));
        assert!(invoices.actions().is_empty());

        let reads_payroll = member(company_id, &["invoice:delete", PAYROLL_READ]);
        let removed = usecase.handle(&reads_payroll, request()).await.unwrap();

        assert!(removed.data.is_removed());
        assert_eq!(invoices.actions().len(), 1);
    }

    #[tokio::test]
    async fn an_issued_note_is_never_removed() {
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
            removal(world.deps.invoices.clone())
                .handle(
                    &member(world.company_id, &["invoice:delete"]),
                    RemoveInvoiceRequest { id: issued.id() }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "invoice_issued",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_invoice_delete_and_the_same_company() {
        let company_id = Uuid::now_v7();
        let invoice = received(company_id, None);
        let usecase = removal(Arc::new(FakeInvoiceRepository::with(vec![invoice.clone()])));

        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &["invoice:update"]),
                    RemoveInvoiceRequest { id: invoice.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("invoice:delete"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &member(Uuid::now_v7(), &["invoice:delete"]),
                    RemoveInvoiceRequest { id: invoice.id() }
                )
                .await,
            Err(UseCaseError::NotFound("invoice"))
        ));
    }
}
