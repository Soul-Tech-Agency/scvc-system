use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, invoice_json};
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
use crate::application::usecases::require_system;
use crate::enterprise::value_objects::invoice::InvoiceOperation;

pub struct LinkPurchaseRequest {
    pub invoice_id: Uuid,
    pub purchase_id: Uuid,
    pub inbox: InboxEntry,
}

pub struct LinkPurchaseResponse {
    /// Whether the note got its link now.
    pub data: bool,
}

/// Links a received note to the purchase opened from it (#154, AC-17), in the place of a link to
/// another purchase (AC-43) and also when its month was closed meanwhile (AC-35). A link to a bill,
/// a sale, a freight, or an input purchase stays.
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
        let purchase = Some(InvoiceOperation::Purchase(request.purchase_id));
        let found = self
            .invoice_repository
            .find_by_id(company_id, request.invoice_id)
            .await?;
        let Some(mut invoice) =
            found.filter(|note| note.is_received() && note.operation() != purchase)
        else {
            return Ok(LinkPurchaseResponse { data: false });
        };
        let holds_the_note = self
            .finance
            .purchase_of_note(company_id, invoice.id(), Some(request.purchase_id))
            .await?
            .is_some_and(|held| held.id == request.purchase_id && held.holds_its_note());
        if !holds_the_note {
            return Ok(LinkPurchaseResponse { data: false });
        }
        if !matches!(
            invoice.operation(),
            None | Some(InvoiceOperation::Purchase(_))
        ) {
            tracing::warn!(
                %company_id,
                invoice_id = %invoice.id(),
                purchase_id = %request.purchase_id,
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
    use crate::application::usecases::invoice::detail::purchase_of;
    use crate::enterprise::entities::invoice::Invoice;

    /// What `actor` gets for the message that `purchase` was opened from `note`, and the
    /// repository after it.
    async fn arrived(
        actor: &Actor,
        note: &Invoice,
        purchase: Uuid,
        finance: FakeFinanceDirectory,
    ) -> (Result<bool, UseCaseError>, Arc<FakeInvoiceRepository>) {
        let invoices = Arc::new(FakeInvoiceRepository::with(vec![note.clone()]));
        let answer = LinkPurchaseUseCase::new(invoices.clone(), Arc::new(finance))
            .handle(
                actor,
                LinkPurchaseRequest {
                    invoice_id: note.id(),
                    purchase_id: purchase,
                    inbox: inbox("fiscal.PurchaseRegistered"),
                },
            )
            .await
            .map(|response| response.data);
        (answer, invoices)
    }

    #[tokio::test]
    async fn the_notes_purchase_takes_the_place_of_the_old_link() {
        let old = InvoiceOperation::Purchase(Uuid::now_v7());
        for before in [None, Some(old)] {
            let company_id = Uuid::now_v7();
            let note = received(company_id, before);
            let opened = purchase(Uuid::now_v7(), "pending", true);
            let finance = FakeFinanceDirectory::default().with_purchase(
                company_id,
                Some(note.id()),
                opened.clone(),
            );

            let (answer, invoices) = arrived(&system(company_id), &note, opened.id, finance).await;

            assert!(answer.unwrap(), "{before:?}");
            let linked = invoices.stored(note.id()).unwrap();
            assert_eq!(
                linked.operation(),
                Some(InvoiceOperation::Purchase(opened.id))
            );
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
            InvoiceOperation::InputPurchase(id),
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

            let (answer, invoices) =
                arrived(&system(company_id), &note, opened.id, finance()).await;

            assert!(!answer.unwrap(), "{linked:?}");
            let stored = invoices.stored(note.id()).unwrap();
            assert_eq!(stored, note);
            assert!(invoices.actions().is_empty());
            assert_eq!(
                purchase_of(&finance(), &stored).await.unwrap(),
                Some(opened)
            );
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

        for finance in [only_the_reversed, both] {
            let (answer, invoices) =
                arrived(&system(company_id), &note, reversed.id, finance).await;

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

            let (answer, invoices) = arrived(&system(company_id), &note, opened.id, finance).await;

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
            Uuid::now_v7(),
            FakeFinanceDirectory::default(),
        )
        .await;

        assert!(matches!(answer, Err(UseCaseError::Forbidden("system"))));
    }
}
