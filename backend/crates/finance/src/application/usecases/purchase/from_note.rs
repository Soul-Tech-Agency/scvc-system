//! The purchase a person opens from a received note (#154, ADR 0060; of supplies, #184): one note
//! opens one purchase at a time, and none while it has a bill.
use std::sync::Arc;

use shared_kernel::nfe::{CompanyRole, NoteDirection};
use shared_kernel::{Actor, Detailed, DetailedStatus, UseCaseError};
use uuid::Uuid;

use super::register::RegisterPurchaseRequest;
use crate::application::ports::fiscal_note_reader::{
    FiscalNoteReader, NoteForTitle, NoteOperationKind, NotePurchase,
};
use crate::application::repositories::traits::fiscal_note_title_repository::FiscalNoteTitleLock;
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::period_lock;
use crate::application::usecases::title::from_fiscal_note::{
    INVOICE_READ, hide_note_of_payroll, hide_payroll_note,
};
use crate::application::usecases::{Repositories, invalid, rule};
use crate::enterprise::entities::purchase::PurchaseNote;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::producer_note::ProducerNote;

/// The note the person opened the purchase from.
pub struct NoteSource {
    pub invoice_id: Uuid,
    pub reader: Arc<dyn FiscalNoteReader>,
    /// Supplies enter the stock by the purchase, so never beside a scale ticket.
    pub supplies: bool,
}

/// `refusal` naming the purchase to who reads its kind.
fn naming(refusal: Detailed, actor: &Actor, (kind, purchase_id): NotePurchase) -> UseCaseError {
    match kind {
        NoteOperationKind::InputPurchase if actor.has("input_purchase:read") => {
            refusal.with_input_purchase(purchase_id)
        }
        NoteOperationKind::Purchase if actor.has("purchase:read") => {
            refusal.with_purchase(purchase_id)
        }
        _ => refusal,
    }
    .into()
}

impl NoteSource {
    /// Before anything is read: the note's own permission, a grain merchant (in a farm it makes a
    /// bill), and no answer about the producer's note but this one, which is already here.
    pub fn authorize(
        &self,
        actor: &Actor,
        request: &mut RegisterPurchaseRequest,
    ) -> Result<(), UseCaseError> {
        actor.require(INVOICE_READ)?;
        if request.farm {
            return Err(invalid(
                "fiscal_invoice_id",
                "Na fazenda, a nota abre só uma conta a pagar.",
            ));
        }
        if !matches!(request.producer_note, None | Some(ProducerNote::WithNote)) {
            return Err(invalid(
                "producer_note",
                "Esta compra vem da nota do produtor: a resposta é \"Sim, a nota já está aqui\".",
            ));
        }
        request.producer_note = Some(ProducerNote::WithNote);
        Ok(())
    }

    /// The note with what its file says, refusing an entry. It reads the file storage, so never
    /// under the note's lock.
    pub async fn read(&self, company_id: Uuid) -> Result<NoteForTitle, UseCaseError> {
        let note = self.find(company_id).await?;
        let reading = self.reader.reading(company_id, self.invoice_id).await?;
        if reading.is_some_and(|reading| reading.direction == NoteDirection::Inbound) {
            return Err(rule(
                "fiscal_note_is_entry",
                "Esta é uma nota de entrada de outra empresa e não abre uma compra. Se ela comprou de você, registre a venda.",
            ));
        }
        Ok(note)
    }

    async fn find(&self, company_id: Uuid) -> Result<NoteForTitle, UseCaseError> {
        let note = self
            .reader
            .note_for_title(company_id, self.invoice_id)
            .await?
            .filter(|note| note.active)
            .ok_or(UseCaseError::NotFound("fiscal_note"))?;
        if note.cte || note.company_role == CompanyRole::Issuer {
            return Err(invalid(
                "fiscal_invoice_id",
                "Só uma NF-e recebida de outro emitente abre uma compra.",
            ));
        }
        Ok(note)
    }

    /// The note's lock, and the note read again under it: refused, as in its draft
    /// (`GET /invoices/{id}/purchase-draft`), once it has a purchase, a bill, or another link.
    pub async fn hold(
        &self,
        repositories: &Repositories,
        actor: &Actor,
        periods: &[PeriodTouch],
    ) -> Result<(Box<dyn FiscalNoteTitleLock>, NoteForTitle), UseCaseError> {
        let company_id = actor.company_id();
        let mut lock = repositories
            .fiscal_note_titles
            .lock(company_id, self.invoice_id, periods)
            .await?;
        let note = self.find(company_id).await?;
        if let Some(purchase) = lock.purchase_using(note.linked_purchase()).await? {
            let refusal = Detailed::new(
                DetailedStatus::UnprocessableEntity,
                "invoice_has_purchase",
                "Esta nota já tem uma compra. Para usar a nota de novo, estorne a compra.",
            );
            return Err(naming(refusal, actor, purchase));
        }
        if let Some(title_id) = lock.live_title().await? {
            drop(lock);
            hide_note_of_payroll(repositories, actor, title_id).await?;
            return Err(rule(
                "invoice_has_title",
                "Esta nota já gerou uma conta. Remova a conta para ligar a nota a outra operação.",
            ));
        }
        match note.operation {
            None | Some((NoteOperationKind::Purchase | NoteOperationKind::InputPurchase, _)) => {
                Ok((lock, note))
            }
            Some((NoteOperationKind::Title, _)) => {
                drop(lock);
                hide_payroll_note(repositories, actor, &note).await?;
                Err(rule(
                    "invoice_linked_to_title",
                    "Esta nota já está ligada a uma conta.",
                ))
            }
            Some(_) => Err(rule(
                "invoice_operation_has_title",
                "Esta nota já tem uma compra, uma venda ou um frete, que já gerou a conta.",
            )),
        }
    }

    /// What the note itself refuses by now. It goes before any other refusal, which may be only what
    /// another purchase of the same note left behind, as the producer's balance.
    pub async fn refusal(
        &self,
        repositories: &Repositories,
        actor: &Actor,
    ) -> Option<UseCaseError> {
        let refused = self.hold(repositories, actor, &[]).await.err()?;
        (!matches!(refused, UseCaseError::Repository(_))).then_some(refused)
    }

    /// `period_lock::commit`, in the transaction that holds the note's lock.
    pub async fn commit(
        &self,
        repositories: &Repositories,
        actor: &Actor,
        mut changes: Changes,
    ) -> Result<bool, UseCaseError> {
        period_lock::check(repositories, &changes).await?;
        let (lock, note) = self.hold(repositories, actor, &changes.periods).await?;
        if self.supplies {
            self.reader.refuse_tied(actor, self.invoice_id).await?;
        }
        changes
            .periods
            .push(PeriodTouch::month(actor.company_id(), note.month()));
        Ok(lock.commit(changes).await?)
    }
}

/// The note a purchase was `opened` from, as it is now: `None` without `invoice:read` or once the
/// note was removed.
pub async fn note_of(
    reader: &dyn FiscalNoteReader,
    actor: &Actor,
    opened: Option<&PurchaseNote>,
) -> Result<Option<PurchaseNote>, UseCaseError> {
    let Some(opened) = opened.filter(|_| actor.has(INVOICE_READ)) else {
        return Ok(None);
    };
    Ok(reader
        .note_for_title(actor.company_id(), opened.invoice_id)
        .await?
        .filter(|note| note.active)
        .map(|note| PurchaseNote {
            invoice_id: note.invoice_id,
            number: note.number,
        }))
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use shared_kernel::events::{Event, PurchaseRegistered};
    use shared_kernel::idempotency::RequestKey;
    use shared_kernel::value_objects::PAYROLL_READ;

    use super::*;
    use crate::application::ports::fakes::fiscal_note_reader::FakeFiscalNoteReader;
    use crate::application::ports::fiscal_note_reader::NoteMark;
    use crate::application::usecases::fixtures::{Kit, date, decode, sacks};
    use crate::application::usecases::purchase::get::{GetPurchaseRequest, GetPurchaseUseCase};
    use crate::application::usecases::purchase::register::{
        RegisterPurchaseResponse, RegisterPurchaseUseCase,
    };
    use crate::application::usecases::purchase::update::{
        UpdatePurchaseRequest, UpdatePurchaseUseCase,
    };
    use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
    use crate::enterprise::value_objects::title_kind::TitleKind;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    const BUYER: [&str; 2] = ["purchase:create", INVOICE_READ];

    struct Case {
        kit: Kit,
        notes: Arc<FakeFiscalNoteReader>,
    }

    impl Case {
        fn new() -> Self {
            let kit = Kit::new();
            kit.stock.set(
                kit.company_id,
                kit.soybean.id,
                Some(kit.producer),
                Some(kit.harvest.id),
                sacks(1_000),
            );
            Self {
                kit,
                notes: Arc::default(),
            }
        }

        fn note(&self) -> Uuid {
            let invoice_id = Uuid::now_v7();
            self.notes.insert(
                self.kit.company_id,
                NoteForTitle {
                    invoice_id,
                    number: "4821".to_string(),
                    issued_on: date("2026-03-09"),
                    recorded_month: None,
                    total: 1_200_000,
                    company_role: CompanyRole::Recipient,
                    cte: false,
                    partner_id: Some(self.kit.producer),
                    duplicatas: Vec::new(),
                    operation: None,
                    mark: NoteMark::Verified,
                    xml_sha256: None,
                    active: true,
                },
            );
            invoice_id
        }

        fn note_with(&self, change: impl FnOnce(&mut NoteForTitle)) -> Uuid {
            let invoice_id = self.note();
            self.notes.change(self.kit.company_id, invoice_id, change);
            invoice_id
        }

        fn request(&self, sacks_count: i64) -> RegisterPurchaseRequest {
            RegisterPurchaseRequest {
                farm: false,
                retry: None,
                producer_id: self.kit.producer,
                product_id: self.kit.soybean.id,
                harvest_id: Some(self.kit.harvest.id),
                quantity: sacks(sacks_count),
                purchased_on: date("2026-03-10"),
                purchased_at: None,
                spot_price: None,
                contract: None,
                producer_note: None,
                withholding_tax_ids: None,
                withholding_reason: None,
                installments: None,
            }
        }

        async fn buy_as(
            &self,
            actor: &Actor,
            invoice_id: Option<Uuid>,
            request: RegisterPurchaseRequest,
        ) -> Result<RegisterPurchaseResponse, UseCaseError> {
            RegisterPurchaseUseCase::new(self.kit.repositories.clone(), self.kit.ports.clone())
                .opened_from(invoice_id, self.notes.clone())
                .handle(actor, request)
                .await
        }

        async fn buy(&self, invoice_id: Uuid) -> Result<RegisterPurchaseResponse, UseCaseError> {
            self.buy_as(&self.kit.owner(), Some(invoice_id), self.request(100))
                .await
        }

        async fn refused(&self, invoice_id: Uuid) -> &'static str {
            code(self.buy(invoice_id).await)
        }

        async fn told(&self, actor: &Actor, id: Uuid) -> Option<PurchaseNote> {
            GetPurchaseUseCase::new(self.kit.repositories.clone(), self.kit.ports.clone())
                .reading_notes(self.notes.clone())
                .handle(actor, GetPurchaseRequest { id, farm: false })
                .await
                .unwrap()
                .fiscal_note
        }

        fn purchases(&self) -> usize {
            self.kit.store.state().purchases.len()
        }
    }

    fn code(refused: Result<RegisterPurchaseResponse, UseCaseError>) -> &'static str {
        match refused.err().unwrap() {
            UseCaseError::Domain(DomainError::Rule { code, .. }) => code,
            UseCaseError::Domain(DomainError::Invalid { field, .. }) => field,
            UseCaseError::NotFound(what) | UseCaseError::Forbidden(what) => what,
            UseCaseError::Detailed(refusal) => refusal.code,
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn a_purchase_opened_from_a_note_keeps_it_and_tells_who_reads_notes() {
        let case = Case::new();
        case.kit.withholding_tax("Funrural", 163, true);
        let invoice_id = case.note();
        let named = PurchaseNote {
            invoice_id,
            number: "4821".to_string(),
        };

        let saved = case.buy(invoice_id).await.unwrap();

        assert_eq!(saved.fiscal_note.as_ref(), Some(&named));
        assert_eq!(saved.data.fiscal_note(), Some(&named));
        assert_eq!(saved.data.producer_note(), Some(ProducerNote::WithNote));
        assert_eq!(saved.data.withholdings().len(), 1);
        let events = case.kit.store.events();
        let registered = events
            .iter()
            .find(|event| event.event_type == PurchaseRegistered::TYPE)
            .unwrap();
        assert_eq!(
            decode::<PurchaseRegistered>(registered).fiscal_invoice_id,
            Some(invoice_id)
        );
        let audited = case.kit.store.actions().pop().unwrap().after.unwrap();
        assert_eq!(audited["purchase"]["fiscal_note"]["number"], "4821");

        let id = saved.data.id();
        assert_eq!(case.told(&case.kit.owner(), id).await, Some(named));
        let blind = case.kit.member(&["purchase:read"]);
        assert_eq!(case.told(&blind, id).await, None);
        case.notes
            .change(case.kit.company_id, invoice_id, |note| note.active = false);
        assert_eq!(case.told(&case.kit.owner(), id).await, None);
    }

    #[tokio::test]
    async fn a_purchase_of_no_note_names_none() {
        let case = Case::new();

        let saved = case
            .buy_as(&case.kit.owner(), None, case.request(100))
            .await
            .unwrap();

        assert_eq!(saved.data.fiscal_note(), None);
        assert_eq!(saved.fiscal_note, None);
        assert_eq!(case.told(&case.kit.owner(), saved.data.id()).await, None);
    }

    #[tokio::test]
    async fn a_used_note_is_refused_each_with_its_code() {
        let case = Case::new();
        let by_hand = case
            .buy_as(&case.kit.owner(), None, case.request(100))
            .await
            .unwrap()
            .data
            .id();
        let opened = case.note();
        let opened_purchase = case.buy(opened).await.unwrap().data.id();
        let linked = |kind, id| case.note_with(|note| note.operation = Some((kind, id)));
        let tied = linked(NoteOperationKind::Purchase, by_hand);
        let billed = case.note();
        let mut bill = case
            .kit
            .manual_title(TitleKind::Payable, "2026-03-20", 10_000);
        bill.name_fiscal_invoice(billed).unwrap();
        case.kit.store_title(&bill);

        for (invoice_id, purchase_id) in [(opened, opened_purchase), (tied, by_hand)] {
            for (actor, told) in [
                (case.kit.owner(), Some(purchase_id)),
                (case.kit.member(&BUYER), None),
            ] {
                match case
                    .buy_as(&actor, Some(invoice_id), case.request(100))
                    .await
                {
                    Err(UseCaseError::Detailed(refusal)) => {
                        assert_eq!(refusal.code, "invoice_has_purchase");
                        assert_eq!(refusal.status, DetailedStatus::UnprocessableEntity);
                        assert_eq!(
                            refusal.message,
                            "Esta nota já tem uma compra. Para usar a nota de novo, estorne a compra."
                        );
                        assert_eq!(refusal.purchase_id, told);
                    }
                    other => panic!("expected the refusal, got {:?}", other.err()),
                }
            }
        }
        assert_eq!(case.refused(billed).await, "invoice_has_title");
        for (kind, expected) in [
            (NoteOperationKind::Title, "invoice_linked_to_title"),
            (NoteOperationKind::Sale, "invoice_operation_has_title"),
            (NoteOperationKind::Freight, "invoice_operation_has_title"),
            (NoteOperationKind::InputPurchase, "invoice_has_purchase"),
        ] {
            let invoice_id = linked(kind, Uuid::now_v7());
            assert_eq!(case.refused(invoice_id).await, expected, "{kind:?}");
        }
        assert_eq!(case.purchases(), 2);
    }

    #[tokio::test]
    async fn a_note_that_made_a_payroll_bill_is_not_found_by_who_cant_see_the_payroll() {
        let case = Case::new();
        let invoice_id = case.note();
        let mut bill = case
            .kit
            .manual_title(TitleKind::Payable, "2026-03-20", 10_000);
        bill.name_fiscal_invoice(invoice_id).unwrap();
        case.kit.store_title(&bill);
        let plain = case.kit.member(&BUYER);
        let answer = async |actor: &Actor| {
            code(
                case.buy_as(actor, Some(invoice_id), case.request(100))
                    .await,
            )
        };
        assert_eq!(answer(&plain).await, "invoice_has_title");

        case.kit.store.seed(|state| {
            for category in &mut state.categories {
                if category.id() == bill.category_id() {
                    category.mark_payroll(true).unwrap();
                }
            }
        });

        assert_eq!(answer(&plain).await, "fiscal_note");
        assert_eq!(answer(&case.kit.owner()).await, "invoice_has_title");
    }

    #[tokio::test]
    async fn the_note_of_a_payroll_bill_is_not_found_by_who_cant_see_the_payroll() {
        let case = Case::new();
        let bill = case
            .kit
            .manual_title(TitleKind::Payable, "2026-03-20", 10_000);
        let invoice_id =
            case.note_with(|note| note.operation = Some((NoteOperationKind::Title, bill.id())));
        let above_the_balance = 2_000;
        let answer = async |actor: &Actor| {
            code(
                case.buy_as(actor, Some(invoice_id), case.request(above_the_balance))
                    .await,
            )
        };
        let plain = case.kit.member(&BUYER);
        assert_eq!(answer(&plain).await, "invoice_linked_to_title");

        case.kit.store.seed(|state| {
            for category in &mut state.categories {
                if category.id() == bill.category_id() {
                    category.mark_payroll(true).unwrap();
                }
            }
        });

        assert_eq!(answer(&plain).await, "fiscal_note");
        let payroll = case
            .kit
            .member(&["purchase:create", INVOICE_READ, PAYROLL_READ]);
        for actor in [case.kit.owner(), payroll] {
            assert_eq!(answer(&actor).await, "invoice_linked_to_title");
        }
    }

    #[tokio::test]
    async fn an_undone_purchase_frees_its_note_once_it_has_no_bill() {
        let case = Case::new();
        let invoice_id = case.note();
        let undo = |id: Uuid, title_kept: bool| {
            case.kit.store.seed(|state| {
                let purchase = state
                    .purchases
                    .iter_mut()
                    .find(|purchase| purchase.id() == id)
                    .unwrap();
                purchase.undo(title_kept, None);
            });
        };

        let first = case.buy(invoice_id).await.unwrap().data.id();
        undo(first, false);
        case.notes.change(case.kit.company_id, invoice_id, |note| {
            note.operation = Some((NoteOperationKind::Purchase, first));
        });
        let second = case.buy(invoice_id).await.unwrap().data.id();
        assert_ne!(first, second);
        undo(second, true);
        let bill = Title::new(TitleDraft {
            company_id: case.kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(case.kit.producer),
            description: "Compra de Soja",
            category_id: case.kit.expense().id(),
            origin: TitleOrigin::Purchase(second),
            installments: vec![InstallmentDraft {
                due_on: date("2026-03-20"),
                amount: 10_000,
            }],
        })
        .unwrap();
        case.kit.store_title(&bill);
        assert_eq!(case.refused(invoice_id).await, "invoice_has_purchase");

        case.kit.store.seed(|state| {
            state
                .titles
                .iter_mut()
                .find(|title| title.id() == bill.id())
                .unwrap()
                .remove();
        });

        assert_ne!(case.buy(invoice_id).await.unwrap().data.id(), second);
    }

    #[tokio::test]
    async fn the_answer_about_the_note_it_was_opened_from_never_changes() {
        let case = Case::new();
        let edit = async |id: Uuid, answer: ProducerNote| {
            UpdatePurchaseUseCase::new(case.kit.repositories.clone(), case.kit.ports.clone())
                .handle(
                    &case.kit.owner(),
                    UpdatePurchaseRequest {
                        id,
                        producer_note: Some(answer),
                        ..UpdatePurchaseRequest::default()
                    },
                )
                .await
        };
        let opened = case.buy(case.note()).await.unwrap().data.id();
        let commits = case.kit.store.commits();

        for answer in [ProducerNote::WithoutNote, ProducerNote::NoteToCome] {
            match edit(opened, answer).await.map(|_| ()) {
                Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                    assert_eq!(field, "producer_note");
                    assert_eq!(
                        message,
                        "Esta compra foi aberta a partir da nota do produtor. Para mudar esta resposta, estorne a compra."
                    );
                }
                other => panic!("{other:?}"),
            }
        }
        edit(opened, ProducerNote::WithNote).await.unwrap();
        assert_eq!(case.kit.store.commits(), commits);

        let typed = case
            .buy_as(&case.kit.owner(), None, case.request(100))
            .await
            .unwrap()
            .data
            .id();
        let changed = edit(typed, ProducerNote::WithoutNote).await.unwrap();
        assert_eq!(
            changed.data.producer_note(),
            Some(ProducerNote::WithoutNote)
        );
    }

    #[tokio::test]
    async fn only_a_received_note_of_another_issuer_opens_a_purchase() {
        let case = Case::new();
        let another_companys = Uuid::now_v7();
        case.notes.insert(
            Uuid::now_v7(),
            NoteForTitle {
                invoice_id: another_companys,
                number: "1".to_string(),
                issued_on: date("2026-03-09"),
                recorded_month: None,
                total: 1,
                company_role: CompanyRole::Recipient,
                cte: false,
                partner_id: None,
                duplicatas: Vec::new(),
                operation: None,
                mark: NoteMark::Verified,
                xml_sha256: None,
                active: true,
            },
        );
        let entry = case.note();
        case.notes
            .set_direction(entry, Some(NoteDirection::Inbound));

        for (invoice_id, expected) in [
            (Uuid::now_v7(), "fiscal_note"),
            (another_companys, "fiscal_note"),
            (case.note_with(|note| note.active = false), "fiscal_note"),
            (case.note_with(|note| note.cte = true), "fiscal_invoice_id"),
            (
                case.note_with(|note| note.company_role = CompanyRole::Issuer),
                "fiscal_invoice_id",
            ),
            (entry, "fiscal_note_is_entry"),
        ] {
            assert_eq!(case.refused(invoice_id).await, expected);
        }
        let unread = case.note();
        case.notes.set_direction(unread, None);
        case.buy(unread).await.unwrap();
        assert_eq!(case.purchases(), 1);
    }

    #[tokio::test]
    async fn another_answer_about_the_note_is_refused_and_so_is_a_farm() {
        let case = Case::new();
        let invoice_id = case.note();
        let buyer = case.kit.member(&BUYER);

        for producer_note in [ProducerNote::NoteToCome, ProducerNote::WithoutNote] {
            let request = RegisterPurchaseRequest {
                producer_note: Some(producer_note),
                ..case.request(100)
            };
            let refused = case.buy_as(&buyer, Some(invoice_id), request).await;
            assert_eq!(code(refused), "producer_note");
        }
        let farm = RegisterPurchaseRequest {
            farm: true,
            ..case.request(100)
        };
        let refused = case.buy_as(&buyer, Some(invoice_id), farm).await;
        assert_eq!(code(refused), "fiscal_invoice_id");
        for granted in [["purchase:create"], [INVOICE_READ]] {
            let actor = case.kit.member(&granted);
            let refused = case
                .buy_as(&actor, Some(invoice_id), case.request(100))
                .await;
            assert!(matches!(refused, Err(UseCaseError::Forbidden(_))));
        }
        assert_eq!(case.purchases(), 0);
        let answered = RegisterPurchaseRequest {
            producer_note: Some(ProducerNote::WithNote),
            ..case.request(100)
        };
        case.buy_as(&buyer, Some(invoice_id), answered)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn the_same_request_twice_answers_the_same_purchase() {
        let case = Case::new();
        for actor in [case.kit.owner(), case.kit.member(&BUYER)] {
            let invoice_id = case.note();
            let retry = RequestKey {
                key: Uuid::now_v7(),
                request_hash: "same".to_string(),
            };
            let send = || {
                let request = RegisterPurchaseRequest {
                    retry: Some(retry.clone()),
                    ..case.request(100)
                };
                case.buy_as(&actor, Some(invoice_id), request)
            };

            let first = send().await.unwrap();
            let again = send().await.unwrap();

            assert!(!first.replayed && again.replayed);
            assert_eq!(first.data.id(), again.data.id());
            assert_eq!(first.fiscal_note, again.fiscal_note);
        }
        assert_eq!(case.purchases(), 2);
    }

    #[tokio::test]
    async fn a_note_bought_meanwhile_is_told_before_the_balance_it_took() {
        let case = Case::new();
        let invoice_id = case.note();
        let buyer = case.kit.member(&BUYER);
        let all = || case.buy_as(&buyer, Some(invoice_id), case.request(1_000));

        all().await.unwrap();

        assert_eq!(code(all().await), "invoice_has_purchase");
        let other = case
            .buy_as(&buyer, Some(case.note()), case.request(1_000))
            .await;
        assert_eq!(code(other), "purchase_above_balance");
    }

    #[tokio::test]
    async fn the_closed_month_of_the_note_refuses_its_purchase() {
        let case = Case::new();
        case.kit
            .store
            .close_month(case.kit.company_id, date("2026-02-01"));
        let of_february = case.note_with(|note| note.issued_on = date("2026-02-20"));
        let recorded_late = case.note_with(|note| {
            note.issued_on = date("2026-02-20");
            note.recorded_month = Some(date("2026-03-01"));
        });

        let refused = case.buy(of_february).await;

        assert!(matches!(
            refused,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-02-01")
        ));
        assert_eq!(case.purchases(), 0);
        case.buy(recorded_late).await.unwrap();
    }
}
