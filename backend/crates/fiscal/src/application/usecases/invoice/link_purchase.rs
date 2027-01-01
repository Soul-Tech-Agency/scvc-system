use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::detail::holding_purchase;
use super::{PERSONAL_FIELDS, invoice_json};
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
use crate::application::usecases::require_system;
use crate::enterprise::value_objects::invoice::InvoiceOperation;

pub struct LinkPurchaseRequest {
    pub invoice_id: Uuid,
    /// Of grain or of supplies.
    pub purchase: InvoiceOperation,
    pub inbox: InboxEntry,
}

pub struct LinkPurchaseResponse {
    /// Whether the note got its link now.
    pub data: bool,
}

/// Links a received note to the purchase opened from it (#154, AC-17; #184, AC-9), in the place of a
/// link to another purchase (AC-43) and also when its month was closed meanwhile (AC-35). A link to a
/// bill, a sale, or a freight stays.
pub struct LinkPurchaseUseCase {
    invoice_repository: Arc<dyn InvoiceRepository>,
    finance: Arc<dyn FinanceDirectory>,
}

impl LinkPurchaseUseCase {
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
        request: LinkPurchaseRequest,
    ) -> Result<LinkPurchaseResponse, UseCaseError> {
        require_system(actor)?;
        let company_id = actor.company_id();
        let purchase = Some(request.purchase);
        let found = self
            .invoice_repository
            .find_by_id(company_id, request.invoice_id)
            .await?;
        let Some(mut invoice) =
            found.filter(|note| note.is_received() && note.operation() != purchase)
        else {
            return Ok(LinkPurchaseResponse { data: false });
        };
        let holding =
            holding_purchase(self.finance.as_ref(), company_id, invoice.id(), purchase).await?;
        if holding != purchase {
            return Ok(LinkPurchaseResponse { data: false });
        }
        if !matches!(
            invoice.operation(),
            None | Some(InvoiceOperation::Purchase(_) | InvoiceOperation::InputPurchase(_))
        ) {
            tracing::warn!(
                %company_id,
                invoice_id = %invoice.id(),
                purchase_id = %request.purchase.id(),
                "the note keeps its link to another operation, not to the purchase opened from it"
            );
            return Ok(LinkPurchaseResponse { data: false });
        }

        let previous = invoice.operation().map(|operation| operation.id());
        let before = invoice_json(&invoice);
        invoice.link(purchase)?;
        let action = ActionPerformed::new(actor, "fiscal.invoice.update", "invoice", invoice.id())
            .before(before)
            .after(invoice_json(&invoice))
            .personal_fields(PERSONAL_FIELDS);
        let data = self
            .invoice_repository
            .link_purchase(&invoice, previous, &request.inbox, &action)
            .await?;

        Ok(LinkPurchaseResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::usecases::fixtures::{inbox, owner, purchase, received, system};
    use crate::application::usecases::invoice::detail::purchases_of;
    use crate::enterprise::entities::invoice::Invoice;

    /// What `actor` gets for the message that `purchase` was opened from `note`, and the
    /// repository after it.
    async fn arrived(
        actor: &Actor,
        note: &Invoice,
        purchase: InvoiceOperation,
        finance: FakeFinanceDirectory,
    ) -> (Result<bool, UseCaseError>, Arc<FakeInvoiceRepository>) {
        let invoices = Arc::new(FakeInvoiceRepository::with(vec![note.clone()]));
        let answer = LinkPurchaseUseCase::new(invoices.clone(), Arc::new(finance))
            .handle(
                actor,
                LinkPurchaseRequest {
                    invoice_id: note.id(),
                    purchase,
                    inbox: inbox("fiscal.PurchaseRegistered"),
                },
            )
            .await
            .map(|response| response.data);
        (answer, invoices)
    }

    #[tokio::test]
    async fn the_notes_purchase_takes_the_place_of_the_old_link() {
        let [old, id] = [(); 2].map(|()| Uuid::now_v7());
        for (before, opened) in [
            (None, InvoiceOperation::Purchase(id)),
            (
                Some(InvoiceOperation::Purchase(old)),
                InvoiceOperation::Purchase(id),
            ),
            (
                Some(InvoiceOperation::InputPurchase(old)),
                InvoiceOperation::Purchase(id),
            ),
            (None, InvoiceOperation::InputPurchase(id)),
            (
                Some(InvoiceOperation::InputPurchase(old)),
                InvoiceOperation::InputPurchase(id),
            ),
            (
                Some(InvoiceOperation::Purchase(old)),
                InvoiceOperation::InputPurchase(id),
            ),
        ] {
            let company_id = Uuid::now_v7();
            let note = received(company_id, before);
            let held = purchase(id, "pending", true);
            let finance = FakeFinanceDirectory::default();
            let finance = match opened {
                InvoiceOperation::Purchase(_) => {
                    finance.with_purchase(company_id, Some(note.id()), held)
                }
                _ => finance.with_input_purchase(company_id, Some(note.id()), held),
            };

            let (answer, invoices) = arrived(&system(company_id), &note, opened, finance).await;

            assert!(answer.unwrap(), "{before:?} {opened:?}");
            let linked = invoices.stored(note.id()).unwrap();
            assert_eq!(linked.operation(), Some(opened));
            let actions = invoices.actions();
            assert_eq!(actions.len(), 1);
            assert_eq!(actions[0].action, "fiscal.invoice.update");
            assert_eq!(actions[0].before, Some(invoice_json(&note)));
            assert_eq!(actions[0].after, Some(invoice_json(&linked)));
        }
    }

    #[tokio::test]
    async fn a_link_to_anything_but_a_purchase_stays_and_the_note_still_tells_its_purchase() {
        let id = Uuid::now_v7();
        for linked in [
            InvoiceOperation::Title(id),
            InvoiceOperation::Sale(id),
            InvoiceOperation::Freight(id),
        ] {
            let company_id = Uuid::now_v7();
            let note = received(company_id, Some(linked));
            let opened = purchase(Uuid::now_v7(), "pending", true);
            let finance = || {
                FakeFinanceDirectory::default().with_purchase(
                    company_id,
                    Some(note.id()),
                    opened.clone(),
                )
            };

            let arriving = InvoiceOperation::Purchase(opened.id);
            let (answer, invoices) = arrived(&system(company_id), &note, arriving, finance()).await;

            assert!(!answer.unwrap(), "{linked:?}");
            let stored = invoices.stored(note.id()).unwrap();
            assert_eq!(stored, note);
            assert!(invoices.actions().is_empty());
            let told = purchases_of(&finance(), company_id, stored.id(), stored.operation())
                .await
                .unwrap();
            assert_eq!((told.grain, told.supplies), (Some(opened), None));
        }
    }

    #[tokio::test]
    async fn a_late_message_never_takes_the_place_of_the_next_purchase() {
        let company_id = Uuid::now_v7();
        let note = received(company_id, None);
        let reversed = purchase(Uuid::now_v7(), "canceled", true);
        let next = purchase(Uuid::now_v7(), "pending", true);
        let only_the_reversed = FakeFinanceDirectory::default().with_purchase(
            company_id,
            Some(note.id()),
            reversed.clone(),
        );
        let both = FakeFinanceDirectory::default()
            .with_purchase(company_id, Some(note.id()), reversed.clone())
            .with_purchase(company_id, Some(note.id()), next);

        let supplies = FakeFinanceDirectory::default().with_input_purchase(
            company_id,
            Some(note.id()),
            purchase(Uuid::now_v7(), "registered", true),
        );

        for finance in [only_the_reversed, both, supplies] {
            let late = InvoiceOperation::Purchase(reversed.id);
            let (answer, invoices) = arrived(&system(company_id), &note, late, finance).await;

            assert!(!answer.unwrap());
            assert_eq!(invoices.stored(note.id()).unwrap().operation(), None);
            assert!(invoices.actions().is_empty());
        }
    }

    #[tokio::test]
    async fn a_note_removed_already_linked_or_of_another_company_gets_no_link() {
        let company_id = Uuid::now_v7();
        let opened = purchase(Uuid::now_v7(), "pending", true);
        let mut removed = received(company_id, None);
        removed.remove().unwrap();
        let linked = received(company_id, Some(InvoiceOperation::Purchase(opened.id)));
        let elsewhere = received(Uuid::now_v7(), None);

        for note in [removed, linked, elsewhere] {
            let finance = FakeFinanceDirectory::default().with_purchase(
                company_id,
                Some(note.id()),
                opened.clone(),
            );

            let arriving = InvoiceOperation::Purchase(opened.id);
            let (answer, invoices) = arrived(&system(company_id), &note, arriving, finance).await;

            assert!(!answer.unwrap());
            assert_eq!(invoices.stored(note.id()).unwrap(), note);
            assert!(invoices.actions().is_empty());
        }
    }

    #[tokio::test]
    async fn only_the_system_links_a_note_to_its_purchase() {
        let company_id = Uuid::now_v7();
        let note = received(company_id, None);

        let (answer, _) = arrived(
            &owner(company_id),
            &note,
            InvoiceOperation::InputPurchase(Uuid::now_v7()),
            FakeFinanceDirectory::default(),
        )
        .await;

        assert!(matches!(answer, Err(UseCaseError::Forbidden("system"))));
    }
}
