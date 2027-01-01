//! A purchase of supplies opened from a received note (#184).
use std::sync::{Arc, Mutex};

use shared_kernel::events::{Event, InputPurchaseOpenedFromNote, InputPurchaseRegistered};
use shared_kernel::idempotency::RequestKey;
use shared_kernel::nfe::{AccessKey, CompanyRole, NoteDirection};
use shared_kernel::{Actor, Detailed, DetailedStatus, DomainError, ErrorRegistered, UseCaseError};
use uuid::Uuid;

use super::get::{GetInputPurchaseRequest, GetInputPurchaseUseCase};
use super::register::{
    InputItemInput, PurchaseFreightInput, RegisterInputPurchaseRequest,
    RegisterInputPurchaseResponse, RegisterInputPurchaseUseCase,
};
use crate::application::ports::fakes::fiscal_note_reader::FakeFiscalNoteReader;
use crate::application::ports::fiscal_note_reader::{
    NoteForTitle, NoteMark, NoteOperationKind, NoteSale,
};
use crate::application::queries::fiscal_note::OperationMatch;
use crate::application::queries::operation::OperationKind;
use crate::application::repositories::fakes::fiscal_note_title_repository::{
    FakeFiscalNoteTitles, FakeRegistered,
};
use crate::application::usecases::fixtures::{Kit, date, decode};
use crate::application::usecases::title::InstallmentInput;
use crate::enterprise::entities::purchase::PurchaseNote;
use crate::enterprise::value_objects::title_kind::TitleKind;

struct Case {
    kit: Kit,
    notes: Arc<FakeFiscalNoteReader>,
    registered: Arc<Mutex<Vec<FakeRegistered>>>,
}

impl Case {
    fn new() -> Self {
        let mut kit = Kit::new();
        let titles = FakeFiscalNoteTitles::new(kit.store.clone());
        let registered = titles.registered.clone();
        kit.repositories.fiscal_note_titles = Arc::new(titles);
        Self {
            kit,
            notes: Arc::default(),
            registered,
        }
    }

    /// R$ 31.500,00, of the supplier, with `change`.
    fn note_with(&self, change: impl FnOnce(&mut NoteForTitle)) -> Uuid {
        let invoice_id = Uuid::now_v7();
        let mut note = NoteForTitle {
            invoice_id,
            number: "5120".to_string(),
            issued_on: date("2026-03-09"),
            recorded_month: None,
            total: 3_150_000,
            company_role: CompanyRole::Recipient,
            cte: false,
            partner_id: Some(self.kit.supplier),
            duplicatas: Vec::new(),
            operation: None,
            mark: NoteMark::Verified,
            xml_sha256: None,
            active: true,
        };
        change(&mut note);
        self.notes.insert(self.kit.company_id, note);
        invoice_id
    }

    fn note(&self) -> Uuid {
        self.note_with(|_| {})
    }

    fn linked(&self, kind: NoteOperationKind, id: Uuid) -> Uuid {
        self.note_with(|note| note.operation = Some((kind, id)))
    }

    /// Items of R$ 25.000,00 and R$ 6.000,00, and R$ 500,00 of freight in the same note.
    fn request(&self) -> RegisterInputPurchaseRequest {
        let item = |cost| InputItemInput {
            product_id: self.kit.diesel.id,
            quantity: 1_000,
            cost,
        };
        let installment = |due_on| InstallmentInput {
            due_on: date(due_on),
            amount: 1_575_000,
        };
        RegisterInputPurchaseRequest {
            retry: None,
            supplier_id: self.kit.supplier,
            invoice_number: Some("5120".to_string()),
            purchased_on: date("2026-03-10"),
            category_id: self.kit.category("Combustível").id(),
            items: vec![item(2_500_000), item(600_000)],
            installments: Some(vec![installment("2026-04-10"), installment("2026-05-10")]),
            paid_from: None,
            freight: Some(PurchaseFreightInput {
                value: 50_000,
                carrier_id: None,
                due_on: None,
            }),
            purchase_request_id: None,
            purchase_request_version: None,
            awaits_delivery: false,
        }
    }

    fn usecase(&self, invoice_id: Uuid) -> RegisterInputPurchaseUseCase {
        RegisterInputPurchaseUseCase::new(self.kit.repositories.clone(), self.kit.ports.clone())
            .with_receipts()
            .opened_from(Some(invoice_id), self.notes.clone())
    }

    async fn buy_as(
        &self,
        actor: &Actor,
        invoice_id: Uuid,
    ) -> Result<RegisterInputPurchaseResponse, UseCaseError> {
        self.usecase(invoice_id).handle(actor, self.request()).await
    }

    async fn buy(&self, invoice_id: Uuid) -> Result<RegisterInputPurchaseResponse, UseCaseError> {
        self.buy_as(&self.kit.owner(), invoice_id).await
    }

    async fn refused(&self, invoice_id: Uuid) -> &'static str {
        code(self.buy(invoice_id).await)
    }

    /// Who registers from a note, and `permission` besides.
    async fn detail(&self, permission: &str, invoice_id: Uuid) -> Detailed {
        let actor = self
            .kit
            .member(&["input_purchase:create", "invoice:read", permission]);
        match self.buy_as(&actor, invoice_id).await.err() {
            Some(UseCaseError::Detailed(refusal)) => Detailed::clone(&refusal),
            other => panic!("{other:?}"),
        }
    }

    async fn told(&self, actor: &Actor, id: Uuid) -> Option<PurchaseNote> {
        GetInputPurchaseUseCase::new(self.kit.repositories.clone(), self.kit.ports.clone())
            .reading_notes(self.notes.clone())
            .handle(actor, GetInputPurchaseRequest { id })
            .await
            .unwrap()
            .fiscal_note
    }

    fn already(&self, kind: OperationKind, on: &str, total: i64) -> Uuid {
        let id = Uuid::now_v7();
        self.registered.lock().unwrap().push(FakeRegistered {
            partner_id: self.kit.supplier,
            total,
            payroll: false,
            found: OperationMatch {
                query: 0,
                kind,
                id,
                date: date(on),
                label: "Registro".to_string(),
            },
        });
        id
    }

    fn undo(&self, id: Uuid, bill_kept: bool) {
        self.kit.store.seed(|state| {
            state
                .input_purchases
                .iter_mut()
                .find(|purchase| purchase.id() == id)
                .unwrap()
                .undo(bill_kept);
        });
    }
}

fn code(refused: Result<RegisterInputPurchaseResponse, UseCaseError>) -> &'static str {
    match refused.err().unwrap() {
        UseCaseError::Domain(DomainError::Rule { code, .. }) => code,
        UseCaseError::Domain(DomainError::Invalid { field, .. }) => field,
        UseCaseError::NotFound(what) | UseCaseError::Forbidden(what) => what,
        UseCaseError::Detailed(refusal) => refusal.code,
        UseCaseError::PeriodClosed { .. } => "period_closed",
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_purchase_keeps_its_note_and_sends_its_link_also_while_the_goods_are_to_come() {
    for awaits_delivery in [false, true] {
        let case = Case::new();
        let invoice_id = case.note();
        let named = PurchaseNote {
            invoice_id,
            number: "5120".to_string(),
        };
        let request = RegisterInputPurchaseRequest {
            awaits_delivery,
            ..case.request()
        };

        let saved = case
            .usecase(invoice_id)
            .handle(&case.kit.owner(), request)
            .await
            .unwrap();

        assert_eq!(saved.fiscal_note.as_ref(), Some(&named));
        assert_eq!(saved.data.fiscal_note(), Some(&named));
        assert_eq!(saved.data.total(), 3_150_000);
        assert_eq!(saved.data.stock_costs(), [2_540_323, 609_677]);
        assert_eq!(case.kit.store.titles().len(), 1);
        let events = case.kit.store.events();
        let enters_stock = events
            .iter()
            .any(|event| event.event_type == InputPurchaseRegistered::TYPE);
        assert_eq!(enters_stock, !awaits_delivery);
        let link = events
            .iter()
            .find(|event| event.event_type == InputPurchaseOpenedFromNote::TYPE)
            .unwrap();
        let link = decode::<InputPurchaseOpenedFromNote>(link);
        assert_eq!(link.input_purchase_id, saved.data.id());
        assert_eq!(link.company_id, case.kit.company_id);
        assert_eq!(link.fiscal_invoice_id, invoice_id);
        let audited = case.kit.store.actions().pop().unwrap().after.unwrap();
        assert_eq!(audited["input_purchase"]["fiscal_note"]["number"], "5120");

        let id = saved.data.id();
        let blind = case.kit.member(&["input_purchase:read"]);
        assert_eq!(case.told(&blind, id).await, None);
        let reader = case.kit.member(&["input_purchase:read", "invoice:read"]);
        assert_eq!(case.told(&reader, id).await, Some(named));
        case.notes
            .change(case.kit.company_id, invoice_id, |note| note.active = false);
        assert_eq!(case.told(&reader, id).await, None);
    }
}

#[tokio::test]
async fn a_purchase_typed_without_a_note_sends_no_link() {
    let case = Case::new();
    let typist = case.kit.member(&["input_purchase:create"]);

    let saved =
        RegisterInputPurchaseUseCase::new(case.kit.repositories.clone(), case.kit.ports.clone())
            .opened_from(None, case.notes.clone())
            .handle(&typist, case.request())
            .await
            .unwrap();

    assert_eq!(saved.fiscal_note, None);
    let events = case.kit.store.events();
    assert!(
        events
            .iter()
            .all(|event| event.event_type != InputPurchaseOpenedFromNote::TYPE)
    );
}

#[tokio::test]
async fn a_used_note_names_its_purchase_only_to_who_reads_that_kind() {
    let case = Case::new();
    let opened = case.note();
    let own = case.buy(opened).await.unwrap().data.id();
    let by_hand = Uuid::now_v7();
    let supplies = case.linked(NoteOperationKind::InputPurchase, by_hand);
    let grain = case.linked(NoteOperationKind::Purchase, by_hand);

    for (invoice_id, permission, supplies_id, grain_id) in [
        (opened, "input_purchase:read", Some(own), None),
        (opened, "purchase:read", None, None),
        (supplies, "input_purchase:read", Some(by_hand), None),
        (grain, "purchase:read", None, Some(by_hand)),
        (grain, "input_purchase:read", None, None),
    ] {
        let refusal = case.detail(permission, invoice_id).await;
        assert_eq!(refusal.code, "invoice_has_purchase");
        assert_eq!(refusal.input_purchase_id, supplies_id);
        assert_eq!(refusal.purchase_id, grain_id);
    }
    assert_eq!(case.kit.store.state().input_purchases.len(), 1);
}

#[tokio::test]
async fn a_note_that_opens_no_purchase_is_refused_each_with_its_code() {
    let case = Case::new();
    let entry = case.note();
    case.notes
        .set_direction(entry, Some(NoteDirection::Inbound));
    let billed = case.note();
    let mut bill = case
        .kit
        .manual_title(TitleKind::Payable, "2026-03-20", 10_000);
    bill.name_fiscal_invoice(billed).unwrap();
    case.kit.store_title(&bill);
    let another = Uuid::now_v7();

    for (invoice_id, expected) in [
        (billed, "invoice_has_title"),
        (
            case.linked(NoteOperationKind::Title, another),
            "invoice_linked_to_title",
        ),
        (
            case.linked(NoteOperationKind::Sale, another),
            "invoice_operation_has_title",
        ),
        (
            case.linked(NoteOperationKind::Freight, another),
            "invoice_operation_has_title",
        ),
        (case.note_with(|note| note.active = false), "fiscal_note"),
        (another, "fiscal_note"),
        (case.note_with(|note| note.cte = true), "fiscal_invoice_id"),
        (
            case.note_with(|note| note.company_role = CompanyRole::Issuer),
            "fiscal_invoice_id",
        ),
        (entry, "fiscal_note_is_entry"),
    ] {
        assert_eq!(case.refused(invoice_id).await, expected);
    }
    assert!(case.kit.store.state().input_purchases.is_empty());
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
    let plain = case.kit.member(&["input_purchase:create", "invoice:read"]);
    let refused = code(case.buy_as(&plain, invoice_id).await);
    assert_eq!(refused, "invoice_has_title");

    case.kit.store.seed(|state| {
        for category in &mut state.categories {
            if category.id() == bill.category_id() {
                category.mark_payroll(true).unwrap();
            }
        }
    });

    let hidden = code(case.buy_as(&plain, invoice_id).await);
    assert_eq!(hidden, "fiscal_note");
    assert_eq!(case.refused(invoice_id).await, "invoice_has_title");
}

#[tokio::test]
async fn it_needs_to_read_notes_besides_registering_purchases() {
    let case = Case::new();
    let invoice_id = case.note();
    for (granted, missing) in [
        ("invoice:read", "input_purchase:create"),
        ("input_purchase:create", "invoice:read"),
    ] {
        let actor = case.kit.member(&[granted]);
        assert_eq!(code(case.buy_as(&actor, invoice_id).await), missing);
    }

    let actor = case.kit.member(&["input_purchase:create", "invoice:read"]);
    assert!(case.buy_as(&actor, invoice_id).await.is_ok());
}

#[tokio::test]
async fn an_undone_purchase_frees_its_note_unless_its_bill_was_being_paid() {
    let case = Case::new();
    let invoice_id = case.note();
    let first = case.buy(invoice_id).await.unwrap().data.id();
    case.notes.change(case.kit.company_id, invoice_id, |note| {
        note.operation = Some((NoteOperationKind::InputPurchase, first));
    });

    case.undo(first, true);
    assert_eq!(case.refused(invoice_id).await, "invoice_has_purchase");

    case.undo(first, false);
    assert!(case.buy(invoice_id).await.is_ok());
}

#[tokio::test]
async fn what_the_supplier_already_has_near_the_note_asks_first() {
    for (kind, total) in [
        (OperationKind::InputPurchase, 3_150_000),
        (OperationKind::Title, 3_150_000),
        (OperationKind::InputPurchase, 3_200_000),
    ] {
        let case = Case::new();
        let invoice_id = case.note_with(|note| note.total = 3_200_000);
        let found = case.already(kind, "2026-04-08", total);
        for (permission, shown) in [
            ("input_purchase:read", kind == OperationKind::InputPurchase),
            ("title:read", kind == OperationKind::Title),
        ] {
            let asked = case.detail(permission, invoice_id).await;
            assert_eq!(asked.code, "possible_duplicate_title");
            assert_eq!(asked.status, DetailedStatus::Conflict);
            let expected = ErrorRegistered {
                kind: kind.as_str().to_string(),
                id: shown.then_some(found),
                label: shown.then(|| "Registro".to_string()),
                date: date("2026-04-08"),
                amount: Some(total),
                reason: Some("same_amount".to_string()),
            };
            assert_eq!(asked.registered, [expected]);
        }
        assert_eq!(case.kit.store.commits(), 0);

        let confirmed = case
            .usecase(invoice_id)
            .confirming_duplicate(true)
            .handle(&case.kit.owner(), case.request())
            .await;

        assert!(confirmed.is_ok());
    }
}

fn sale_key() -> AccessKey {
    AccessKey::new("52060433009911002506550120000007800267301615").unwrap()
}

impl Case {
    /// The note of the whole value of a sale, named by these notes.
    fn sale_of(&self, trips: &[Uuid]) -> Uuid {
        let invoice_id = self.note_with(|note| note.total = 9_000_000);
        self.notes.of_sale(
            invoice_id,
            NoteSale {
                keys: vec![sale_key()],
                sale: None,
                trips: trips.to_vec(),
            },
        );
        invoice_id
    }
}

#[tokio::test]
async fn the_note_of_the_sale_asks_about_the_purchase_of_a_delivery_that_names_it() {
    for linked_by_hand in [false, true] {
        let case = Case::new();
        let trip = case.note();
        let source = if linked_by_hand { case.note() } else { trip };
        let bought = case.buy(source).await.unwrap().data.id();
        if linked_by_hand {
            case.notes.change(case.kit.company_id, trip, |note| {
                note.operation = Some((NoteOperationKind::InputPurchase, bought));
            });
        }
        let sale = case.sale_of(&[trip]);

        for (permission, shown) in [("input_purchase:read", true), ("purchase:read", false)] {
            let asked = case.detail(permission, sale).await;

            assert_eq!(asked.code, "possible_duplicate_title");
            assert_eq!(asked.status, DetailedStatus::Conflict);
            assert!(asked.message.contains("uma entrega dela já está"));
            let expected = ErrorRegistered {
                kind: "input_purchase".to_string(),
                id: shown.then_some(bought),
                label: shown.then(|| "Compra de insumos de 10/03/2026".to_string()),
                date: date("2026-03-10"),
                amount: shown.then_some(3_150_000),
                reason: Some("sale_trip".to_string()),
            };
            assert_eq!(asked.registered, [expected]);
        }
        assert_eq!(case.kit.store.commits(), 1);

        let confirmed = case
            .usecase(sale)
            .confirming_duplicate(true)
            .handle(&case.kit.owner(), case.request())
            .await;

        assert!(confirmed.is_ok());
    }
}

#[tokio::test]
async fn the_purchase_of_a_delivery_with_the_same_amount_is_listed_once() {
    let case = Case::new();
    let trip = case.note();
    let bought = case.buy(trip).await.unwrap().data.id();
    case.already(OperationKind::InputPurchase, "2026-03-10", 3_150_000);
    case.registered.lock().unwrap()[0].found.id = bought;
    let other = case.already(OperationKind::InputPurchase, "2026-03-11", 3_150_000);
    let sale = case.sale_of(&[trip]);

    for (permission, ids) in [
        ("input_purchase:read", [Some(bought), Some(other)]),
        ("purchase:read", [None, None]),
    ] {
        let asked = case.detail(permission, sale).await.registered;

        let listed: Vec<_> = asked
            .iter()
            .map(|found| (found.id, found.reason.as_deref()))
            .collect();
        assert_eq!(
            listed,
            [(ids[0], Some("sale_trip")), (ids[1], Some("same_amount"))]
        );
    }
}

#[tokio::test]
async fn the_purchase_of_a_delivery_whose_note_was_removed_still_asks() {
    for linked_by_hand in [false, true] {
        let case = Case::new();
        let trip = case.note();
        let source = if linked_by_hand { case.note() } else { trip };
        let bought = case.buy(source).await.unwrap().data.id();
        case.notes.change(case.kit.company_id, trip, |note| {
            note.operation = Some((NoteOperationKind::InputPurchase, bought));
            note.active = false;
        });

        assert_eq!(
            case.refused(case.sale_of(&[trip])).await,
            "possible_duplicate_title"
        );
    }
}

#[tokio::test]
async fn a_delivery_without_a_purchase_in_force_asks_nothing() {
    let case = Case::new();
    let trip = case.note();
    let canceled = case.buy(trip).await.unwrap().data.id();
    case.undo(canceled, false);

    assert!(case.buy(case.sale_of(&[trip, case.note()])).await.is_ok());
}

#[tokio::test]
async fn a_delivery_is_refused_when_its_sale_enters_a_purchase_before_it_is_saved() {
    let case = Case::new();
    let trip = case.note();
    let sale = NoteSale {
        keys: vec![sale_key()],
        sale: Some(sale_key()),
        trips: Vec::new(),
    };
    case.notes.of_sale(trip, sale);
    let refusal = Detailed::new(
        DetailedStatus::UnprocessableEntity,
        "invoice_sale_has_purchase",
        "O valor desta nota já está na compra da nota 1234.",
    );
    case.notes.buy_late(sale_key(), refusal);

    let refused = case
        .usecase(trip)
        .confirming_duplicate(true)
        .handle(&case.kit.owner(), case.request())
        .await;

    assert_eq!(code(refused), "invoice_sale_has_purchase");
    assert_eq!(case.kit.store.commits(), 0);
}

#[tokio::test]
async fn the_assistant_never_opens_a_purchase_from_a_note() {
    let case = Case::new();
    let invoice_id = case.note();
    let assistant = case.kit.owner().with_assistant_connection(Uuid::now_v7());

    let refused = case.buy_as(&assistant, invoice_id).await;
    let typed =
        RegisterInputPurchaseUseCase::new(case.kit.repositories.clone(), case.kit.ports.clone())
            .opened_from(None, case.notes.clone())
            .handle(&assistant, case.request())
            .await;

    assert_eq!(code(refused), "input_purchase:create");
    assert!(typed.is_ok());
}

#[tokio::test]
async fn another_amount_or_a_far_date_asks_nothing() {
    let case = Case::new();
    case.already(OperationKind::InputPurchase, "2026-04-09", 3_150_000);
    case.already(OperationKind::InputPurchase, "2026-03-10", 3_100_000);

    assert!(case.buy(case.note()).await.is_ok());
}

#[tokio::test]
async fn who_arrives_second_is_told_of_the_purchase_and_not_asked() {
    let case = Case::new();
    let invoice_id = case.note();
    case.buy(invoice_id).await.unwrap();
    case.already(OperationKind::InputPurchase, "2026-03-10", 3_150_000);

    assert_eq!(case.refused(invoice_id).await, "invoice_has_purchase");
}

#[tokio::test]
async fn what_fiscal_refuses_of_the_note_saves_nothing() {
    let case = Case::new();
    let tied = case.note();
    let refusal = Detailed::new(
        DetailedStatus::UnprocessableEntity,
        "invoice_has_ticket",
        "Esta nota está ligada ao ticket 48250.",
    );
    case.notes.refuse_supplies_of(tied, refusal.clone());

    assert_eq!(case.detail("title:read", tied).await, refusal);
    assert_eq!(case.kit.store.commits(), 0);
}

#[tokio::test]
async fn the_month_that_counts_is_the_one_the_note_was_recorded_in() {
    let case = Case::new();
    case.kit
        .store
        .close_month(case.kit.company_id, date("2026-02-01"));
    let closed = case.note_with(|note| note.issued_on = date("2026-02-20"));
    let late = case.note_with(|note| {
        note.issued_on = date("2026-02-20");
        note.recorded_month = Some(date("2026-03-01"));
    });

    assert_eq!(case.refused(closed).await, "period_closed");
    assert!(case.buy(late).await.is_ok());
}

#[tokio::test]
async fn the_same_form_sent_twice_saves_one_purchase() {
    let case = Case::new();
    let invoice_id = case.note();
    let actor = case.kit.owner();
    let retry = RequestKey {
        key: Uuid::now_v7(),
        request_hash: "a".repeat(64),
    };
    let mut sent = Vec::new();
    for _ in 0..2 {
        let request = RegisterInputPurchaseRequest {
            retry: Some(retry.clone()),
            ..case.request()
        };
        let saved = case.usecase(invoice_id).handle(&actor, request).await;
        sent.push(saved.unwrap());
    }

    assert!(sent[1].replayed);
    assert_eq!(sent[1].data.id(), sent[0].data.id());
    assert!(sent[1].fiscal_note.is_some());
    assert_eq!(case.kit.store.commits(), 1);
}
