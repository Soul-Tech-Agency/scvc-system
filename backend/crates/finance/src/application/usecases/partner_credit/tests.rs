use std::collections::BTreeSet;

use shared_kernel::DomainError;

use super::give_back::{ReturnCreditRequest, ReturnCreditUseCase};
use super::undo::{UndoCreditMoveRequest, UndoCreditMoveUseCase};
use super::use_on_bill::{UseCreditRequest, UseCreditUseCase};
use super::*;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::commercial::undo_sale;
use crate::application::usecases::fixtures::{Kit, WITHOUT_PAY, date};
use crate::application::usecases::receiving_capacity::{
    ReceivingCapacityRequest, ReceivingCapacityUseCase,
};
use crate::application::usecases::reversal::asked_by;
use crate::application::usecases::reversal_tests::{delivered, to_be_fixed};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::application::usecases::title::get::{
    GetTitleRequest, GetTitleResponse, GetTitleUseCase,
};
use crate::enterprise::entities::partner_credit::PartnerCreditMove;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
use crate::enterprise::value_objects::calendar::{first_of_month, today};
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const REASON: &str = "Venda desfeita, o comprador deixou o valor.";

struct Paid {
    title: Title,
    settlement: Settlement,
}

fn bill(kit: &Kit, kind: TitleKind, origin: TitleOrigin, amount: i64) -> Title {
    bill_of(kit, kit.buyer, kind, origin, amount)
}

fn bill_of(
    kit: &Kit,
    partner_id: Uuid,
    kind: TitleKind,
    origin: TitleOrigin,
    amount: i64,
) -> Title {
    let title = Title::new(TitleDraft {
        company_id: kit.company_id,
        kind,
        partner_id: Some(partner_id),
        description: "Venda de soja",
        category_id: kit.income().id(),
        origin,
        installments: vec![InstallmentDraft {
            due_on: date("2026-04-10"),
            amount,
        }],
    })
    .unwrap();
    kit.store_title(&title);
    title
}

async fn pay(kit: &Kit, title: Title, amount: i64, interest: i64, discount: i64) -> Paid {
    let account = kit.account("Caixa", 0);
    let settlement = RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            RegisterSettlementRequest {
                card_id: None,
                installments: None,
                retry: None,
                title_id: title.id(),
                version: None,
                installment_number: 1,
                account_id: account.id(),
                amount,
                interest,
                discount,
                settled_on: date("2026-04-10"),
            },
        )
        .await
        .unwrap()
        .data;
    Paid { title, settlement }
}

async fn sold(kit: &Kit) -> Paid {
    let title = bill(
        kit,
        TitleKind::Receivable,
        TitleOrigin::Sale(Uuid::now_v7()),
        1_000,
    );
    pay(kit, title, 1_000, 0, 0).await
}

async fn keep(
    kit: &Kit,
    actor: &Actor,
    settlement: &Settlement,
    active: bool,
) -> Result<(), UseCaseError> {
    let mut usecase = RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .asking_refund_proof()
        .stating_correction(Some(false))
        .keeping_as_credit(true);
    if !active {
        usecase = usecase.without_credit();
    }
    usecase
        .handle(
            actor,
            RemoveSettlementRequest {
                id: settlement.id(),
                reason: REASON.to_string(),
            },
        )
        .await
        .map(|_| ())
}

async fn read(kit: &Kit, actor: &Actor, title: &Title) -> GetTitleResponse {
    GetTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(actor, GetTitleRequest { id: title.id() })
        .await
        .unwrap()
}

fn code(result: Result<(), UseCaseError>) -> &'static str {
    match result {
        Ok(()) => "ok",
        Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
        Err(UseCaseError::NotFound(_)) => "not_found",
        Err(UseCaseError::PeriodClosed { .. }) => "period_closed",
        Err(UseCaseError::Forbidden(_) | UseCaseError::ForbiddenBecause { .. }) => "forbidden",
        Err(error) => panic!("unexpected error: {error:?}"),
    }
}

fn assert_nothing_changed(kit: &Kit, commits: usize) {
    let state = kit.store.state();
    assert!(state.partner_credits.is_empty());
    assert!(!state.settlements[0].is_removed());
    assert!(!state.transactions[0].is_removed());
    drop(state);
    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn the_credit_is_what_entered_the_account_and_its_money_stays_there() {
    let kit = Kit::new();
    let title = bill(
        &kit,
        TitleKind::Receivable,
        TitleOrigin::Sale(Uuid::now_v7()),
        1_000,
    );
    let paid = pay(&kit, title, 1_000, 20, 50).await;
    let before = kit.store.state().transactions.clone();

    keep(&kit, &kit.owner(), &paid.settlement, true)
        .await
        .unwrap();

    let state = kit.store.state();
    assert_eq!(state.transactions, before);
    assert!(state.settlements[0].is_removed());
    assert_eq!(state.titles[0].open_amount(), 1_000);
    let [credit] = state.partner_credits.as_slice() else {
        panic!("one credit: {:?}", state.partner_credits);
    };
    assert_eq!((credit.partner_id, credit.amount), (kit.buyer, 970));
    assert_eq!(credit.settlement_id, Some(paid.settlement.id()));
    drop(state);
    let action = kit.store.actions().last().unwrap().clone();
    assert_eq!(action.action, "finance.settlement.remove");
    let after = action.after.unwrap();
    assert_eq!(after["customer_credit"]["amount"], 970);
    assert!(after["transaction_id"].is_null());
}

#[tokio::test]
async fn an_undone_sale_paid_in_part_leaves_nothing_to_receive_and_the_credit() {
    let kit = Kit::new();
    let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
    let title = bill(
        &kit,
        TitleKind::Receivable,
        TitleOrigin::Sale(sale.id()),
        1_000_000,
    );
    let paid = pay(&kit, title, 400_000, 0, 0).await;
    keep(&kit, &kit.owner(), &paid.settlement, true)
        .await
        .unwrap();
    let mut changes = Changes::default();

    let undone = undo_sale(
        &kit.repositories,
        &kit.owner(),
        sale,
        asked_by(&kit.owner(), ReversalReason::TicketReversed),
        &mut changes,
    )
    .await
    .unwrap();

    assert_eq!(undone.sale.status(), CommercialStatus::Canceled);
    let [Stored::Changed(title)] = changes.titles.as_slice() else {
        panic!("one bill: {:?}", changes.titles);
    };
    assert!(title.is_reversed());
    assert_eq!(title.open_amount(), 0);
    assert_eq!(kit.store.state().partner_credits[0].amount, 400_000);
}

#[tokio::test]
async fn the_bill_of_a_sale_undone_while_paid_is_retired_with_the_credit() {
    let kit = Kit::new();
    let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
    let title = bill(
        &kit,
        TitleKind::Receivable,
        TitleOrigin::Sale(sale.id()),
        1_000,
    );
    let paid = pay(&kit, title, 400, 0, 0).await;
    kit.store.seed(|state| state.sales[0].undo(true));

    keep(&kit, &kit.owner(), &paid.settlement, true)
        .await
        .unwrap();

    let state = kit.store.state();
    assert!(state.titles[0].is_reversed());
    assert_eq!(state.titles[0].open_amount(), 0);
    assert_eq!(state.partner_credits[0].amount, 400);
}

#[tokio::test]
async fn only_a_payment_received_for_a_sale_becomes_a_credit() {
    for (kind, origin) in [
        (TitleKind::Payable, TitleOrigin::Purchase(Uuid::now_v7())),
        (
            TitleKind::Receivable,
            TitleOrigin::Withdrawal(Uuid::now_v7()),
        ),
        (TitleKind::Receivable, TitleOrigin::Fixation(Uuid::now_v7())),
        (TitleKind::Receivable, TitleOrigin::Manual),
    ] {
        let kit = Kit::new();
        let title = bill(&kit, kind, origin, 1_000);
        let paid = pay(&kit, title, 1_000, 0, 0).await;
        let commits = kit.store.commits();

        let result = keep(&kit, &kit.owner(), &paid.settlement, true).await;

        assert_eq!(code(result), "customer_credit_not_allowed", "{origin:?}");
        assert_nothing_changed(&kit, commits);
        let shown = read(&kit, &kit.owner(), &paid.title).await;
        assert!(shown.can_keep_as_credit.is_empty(), "{origin:?}");
    }
}

#[tokio::test]
async fn only_a_person_who_reverses_payments_and_reads_entries_keeps_a_credit() {
    let kit = Kit::new();
    let paid = sold(&kit).await;
    let commits = kit.store.commits();
    let key = Actor::integration(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        kit.company_id,
        BTreeSet::from(["settlement:delete".to_string(), "title:read".to_string()]),
    );

    for actor in [
        kit.member(&["settlement:create", "title:read", "transaction:read"]),
        kit.member(&["settlement:delete", "title:read"]),
        kit.owner().with_assistant_connection(Uuid::now_v7()),
        key,
    ] {
        let result = keep(&kit, &actor, &paid.settlement, true).await;

        assert_eq!(code(result), "forbidden");
        assert_nothing_changed(&kit, commits);
        let shown = read(&kit, &actor, &paid.title).await;
        assert!(shown.can_keep_as_credit.is_empty());
    }
    let member = kit.member(&["settlement:delete", "title:read", "transaction:read"]);
    let shown = read(&kit, &member, &paid.title).await;
    assert_eq!(shown.can_keep_as_credit, [paid.settlement.id()]);
    assert_eq!(
        code(keep(&kit, &member, &paid.settlement, true).await),
        "ok"
    );
}

#[tokio::test]
async fn a_closed_month_keeps_the_payment() {
    let kit = Kit::new();
    let paid = sold(&kit).await;
    let account_id = paid.settlement.account_id().unwrap();
    kit.store
        .close_period(kit.company_id, account_id, date("2026-04-01"));
    let commits = kit.store.commits();

    let result = keep(&kit, &kit.owner(), &paid.settlement, true).await;

    assert_eq!(code(result), "period_closed");
    assert_nothing_changed(&kit, commits);
}

#[tokio::test]
async fn no_credit_is_kept_while_the_release_has_it_off() {
    let kit = Kit::new();
    let paid = sold(&kit).await;
    let commits = kit.store.commits();

    let result = keep(&kit, &kit.owner(), &paid.settlement, false).await;

    assert_eq!(code(result), "customer_credit_unavailable");
    assert_nothing_changed(&kit, commits);
    let shown = GetTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .without_credit()
        .handle(
            &kit.owner(),
            GetTitleRequest {
                id: paid.title.id(),
            },
        )
        .await
        .unwrap();
    assert!(shown.can_keep_as_credit.is_empty());
}

#[tokio::test]
async fn a_second_reversal_finds_nothing_and_makes_no_second_credit() {
    let kit = Kit::new();
    let paid = sold(&kit).await;
    keep(&kit, &kit.owner(), &paid.settlement, true)
        .await
        .unwrap();

    let again = keep(&kit, &kit.owner(), &paid.settlement, true).await;

    assert_eq!(code(again), "not_found");
    assert_eq!(kit.store.state().partner_credits.len(), 1);
}

#[tokio::test]
async fn every_receivable_of_the_customer_shows_his_credit_and_no_one_elses_does() {
    let kit = Kit::new();
    let paid = sold(&kit).await;
    assert_eq!(
        read(&kit, &kit.owner(), &paid.title)
            .await
            .can_keep_as_credit,
        [paid.settlement.id()]
    );
    let owner = kit.owner();
    kit.members
        .set(kit.company_id, owner.user_id().unwrap(), "Maria");
    keep(&kit, &owner, &paid.settlement, true).await.unwrap();
    let next = bill(&kit, TitleKind::Receivable, TitleOrigin::Manual, 500);
    let payable = bill(&kit, TitleKind::Payable, TitleOrigin::Manual, 500);
    let other = bill_of(
        &kit,
        kit.producer,
        TitleKind::Receivable,
        TitleOrigin::Manual,
        500,
    );

    let shown = read(&kit, &owner, &next).await.customer_credits;

    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].line.credit.amount, 1_000);
    assert_eq!(shown[0].line.title_id, paid.title.id());
    assert_eq!(shown[0].line.reason.as_deref(), Some(REASON));
    let author = shown[0].line.credit.created_by;
    assert_eq!(
        shown[0].names.get(&author).map(String::as_str),
        Some("Maria")
    );
    for title in [&payable, &other] {
        assert!(read(&kit, &owner, title).await.customer_credits.is_empty());
    }
}

#[tokio::test]
async fn no_other_company_reads_the_credit() {
    let kit = Kit::new();
    let paid = sold(&kit).await;
    keep(&kit, &kit.owner(), &paid.settlement, true)
        .await
        .unwrap();
    let credits = async |company_id| {
        kit.repositories
            .settlements
            .partner_credits(company_id, kit.buyer)
            .await
            .unwrap()
            .len()
    };

    assert_eq!(credits(kit.company_id).await, 1);
    assert_eq!(credits(Uuid::now_v7()).await, 0);
}

#[tokio::test]
async fn why_and_by_whom_goes_only_to_who_reads_the_audit() {
    let kit = Kit::new();
    let paid = sold(&kit).await;
    let owner = kit.owner();
    kit.members
        .set(kit.company_id, owner.user_id().unwrap(), "Maria");
    keep(&kit, &owner, &paid.settlement, true).await.unwrap();
    let auditor = kit.member(&["title:read", "change_record:read"]);
    let key = Actor::integration(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        kit.company_id,
        BTreeSet::from(["title:read".to_string(), "change_record:read".to_string()]),
    );

    for (actor, sees) in [
        (kit.owner(), true),
        (auditor.clone(), true),
        (kit.member(&["title:read", "settlement:read"]), false),
        (auditor.with_assistant_connection(Uuid::now_v7()), false),
        (key, false),
    ] {
        let shown = read(&kit, &actor, &paid.title).await.customer_credits;

        assert_eq!(shown[0].line.credit.amount, 1_000);
        assert_eq!(shown[0].line.title_id, paid.title.id());
        assert_eq!(shown[0].line.reason.as_deref(), sees.then_some(REASON));
        assert_eq!(shown[0].names.is_empty(), !sees);
    }
}

const UNDONE: &str = "Usado na conta errada.";

/// A credit of 1.000 of the buyer, and a new bill of his.
async fn credited(kit: &Kit, bill_amount: i64) -> (Uuid, Title) {
    let paid = sold(kit).await;
    keep(kit, &kit.owner(), &paid.settlement, true)
        .await
        .unwrap();
    let next = bill(kit, TitleKind::Receivable, TitleOrigin::Manual, bill_amount);
    let credit_id = kit.store.state().partner_credits[0].id;
    (credit_id, next)
}

fn version(kit: &Kit, title: &Title) -> i64 {
    let state = kit.store.state();
    let stored = state.titles.iter().find(|stored| stored.id() == title.id());
    stored.unwrap().version()
}

fn open(kit: &Kit, title: &Title) -> i64 {
    let state = kit.store.state();
    let stored = state.titles.iter().find(|stored| stored.id() == title.id());
    stored.unwrap().open_amount()
}

async fn use_credit(
    kit: &Kit,
    actor: &Actor,
    credit_id: Uuid,
    title: &Title,
    amount: i64,
) -> Result<PartnerCreditMove, UseCaseError> {
    UseCreditUseCase::new(kit.repositories.clone())
        .handle(
            actor,
            UseCreditRequest {
                credit_id,
                title_id: title.id(),
                version: version(kit, title),
                amount,
            },
        )
        .await
}

async fn undo_move(
    kit: &Kit,
    actor: &Actor,
    entry: &PartnerCreditMove,
) -> Result<PartnerCreditMove, UseCaseError> {
    UndoCreditMoveUseCase::new(kit.repositories.clone())
        .handle(
            actor,
            UndoCreditMoveRequest {
                credit_id: entry.credit_id,
                move_id: entry.id,
                reason: UNDONE.to_string(),
            },
        )
        .await
}

fn code_of<T>(result: Result<T, UseCaseError>) -> &'static str {
    match result {
        Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
        other => code(other.map(|_| ())),
    }
}

fn return_request(credit_id: Uuid, account_id: Uuid, amount: i64) -> ReturnCreditRequest {
    ReturnCreditRequest {
        credit_id,
        account_id,
        amount,
        returned_on: date("2026-04-20"),
        refund_document_id: Uuid::now_v7(),
        amount_confirmed: false,
    }
}

#[tokio::test]
async fn a_credit_pays_a_part_of_a_new_bill_and_no_money_moves() {
    let kit = Kit::new();
    let (credit_id, next) = credited(&kit, 5_000).await;
    let money = kit.store.state().transactions.clone();

    let entry = use_credit(&kit, &kit.owner(), credit_id, &next, 600)
        .await
        .unwrap();

    assert_eq!((entry.amount, entry.moved_on), (600, today()));
    assert_eq!(open(&kit, &next), 4_400);
    assert_eq!(kit.store.state().transactions, money);
    let shown = read(&kit, &kit.owner(), &next).await;
    let [credit] = shown.customer_credits.as_slice() else {
        panic!("one credit: {:?}", shown.customer_credits);
    };
    assert_eq!(credit.line.balance(), 400);
    assert!(credit.can_use && credit.can_return);
    assert_eq!(
        credit.line.moves[0].title.as_ref().map(|(id, _)| *id),
        Some(next.id())
    );
    let action = kit.store.actions().last().unwrap().clone();
    assert_eq!(action.action, "finance.partner_credit.use");
    let after = action.after.unwrap();
    assert_eq!(after["balance_before"], 1_000);
    assert_eq!(after["balance_after"], 400);
}

#[tokio::test]
async fn what_is_left_of_a_credit_is_not_money_to_receive_grain() {
    let kit = Kit::new();
    let (credit_id, next) = credited(&kit, 5_000).await;
    let figures = async || {
        ReceivingCapacityUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), ReceivingCapacityRequest)
            .await
            .unwrap()
            .data
    };

    let kept = figures().await;
    use_credit(&kit, &kit.owner(), credit_id, &next, 600)
        .await
        .unwrap();
    let used = figures().await;

    assert_eq!(
        (kept.cash, kept.receivable, kept.customer_credits),
        (1_000, 1_000, 1_000)
    );
    assert_eq!(kept.capacity, Some(1_000));
    assert_eq!((used.cash, used.customer_credits), (1_000, 400));
    assert_eq!(used.capacity, Some(1_600));
}

#[tokio::test]
async fn a_use_undone_opens_the_bill_and_gives_the_credit_back() {
    let kit = Kit::new();
    let (credit_id, next) = credited(&kit, 5_000).await;
    let entry = use_credit(&kit, &kit.owner(), credit_id, &next, 1_000)
        .await
        .unwrap();

    undo_move(&kit, &kit.owner(), &entry).await.unwrap();

    let action = kit.store.actions().pop().unwrap();
    assert_eq!(action.action, "finance.partner_credit.undo");
    assert_eq!(action.read_permission.as_deref(), Some("title:read"));
    assert_eq!(open(&kit, &next), 5_000);
    let line = kit
        .repositories
        .settlements
        .partner_credit(kit.company_id, credit_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(line.balance(), 1_000);
    let undone = line.moves[0].entry.undone.as_ref().unwrap();
    assert_eq!(undone.reason.as_deref(), Some(UNDONE));
    assert_eq!(
        code_of(undo_move(&kit, &kit.owner(), &entry).await),
        "customer_credit_move_undone"
    );
}

#[tokio::test]
async fn a_credit_is_used_only_on_an_open_receivable_of_the_same_customer_up_to_its_balance() {
    let kit = Kit::new();
    let (credit_id, next) = credited(&kit, 5_000).await;
    let small = bill(&kit, TitleKind::Receivable, TitleOrigin::Manual, 300);
    let payable = bill(&kit, TitleKind::Payable, TitleOrigin::Manual, 5_000);
    let other = bill_of(
        &kit,
        kit.producer,
        TitleKind::Receivable,
        TitleOrigin::Manual,
        5_000,
    );
    let commits = kit.store.commits();

    for (title, amount, expected) in [
        (&next, 0, "amount"),
        (&next, 1_001, "customer_credit_exceeded"),
        (&small, 301, "settlement_exceeds_installment"),
        (&payable, 100, "customer_credit_other_partner"),
        (&other, 100, "customer_credit_other_partner"),
    ] {
        let result = use_credit(&kit, &kit.owner(), credit_id, title, amount).await;
        assert_eq!(code_of(result), expected);
    }
    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn the_bill_of_an_undone_sale_takes_no_credit() {
    let kit = Kit::new();
    let (credit_id, _) = credited(&kit, 100).await;
    let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
    let waiting = bill(
        &kit,
        TitleKind::Receivable,
        TitleOrigin::Sale(sale.id()),
        5_000,
    );
    kit.store.seed(|state| state.sales[0].undo(true));

    let result = use_credit(&kit, &kit.owner(), credit_id, &waiting, 100).await;

    assert_eq!(code_of(result), "customer_credit_bill_undone");
    let shown = read(&kit, &kit.owner(), &waiting).await.customer_credits;
    assert!(!shown[0].can_use && shown[0].can_return);
}

#[tokio::test]
async fn a_fixations_bill_with_every_load_undone_takes_no_credit_only_with_the_switch_on() {
    let kit = Kit::new();
    let (credit_id, _) = credited(&kit, 100).await;
    let contract = to_be_fixed(&kit);
    let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");
    let sale = delivered(&kit, &contract, 100).await;
    let origin = TitleOrigin::Fixation(fixation.id());
    let live = kit.store.live_titles();
    let waiting = live.iter().find(|title| title.origin() == origin).unwrap();
    let waiting = kit.pay(waiting, 400);
    kit.store.seed(|state| {
        let mut sales = state.sales.iter_mut();
        sales
            .find(|load| load.id() == sale.id())
            .unwrap()
            .undo(true);
    });
    use_credit(&kit, &kit.owner(), credit_id, &waiting, 100)
        .await
        .unwrap();

    kit.store.seed(|state| state.undone_left_zero = true);

    let refused = use_credit(&kit, &kit.owner(), credit_id, &waiting, 100).await;
    assert_eq!(code_of(refused), "customer_credit_bill_undone");
    let shown = read(&kit, &kit.owner(), &waiting).await.customer_credits;
    assert!(!shown[0].can_use);
}

#[tokio::test]
async fn using_asks_who_settles_and_undoing_or_returning_who_reverses_always_on_screen() {
    let kit = Kit::new();
    let (credit_id, next) = credited(&kit, 5_000).await;
    let account = kit.account("Banco", 0);
    let give_back = async |actor: &Actor| {
        let request = return_request(credit_id, account.id(), 100);
        ReturnCreditUseCase::new(kit.repositories.clone())
            .handle(actor, request)
            .await
    };
    let permissions = ["settlement:create", "settlement:delete", "title:read"];
    let key = Actor::integration(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        kit.company_id,
        permissions.map(str::to_string).into(),
    );
    let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());
    let settles = kit.member(&["settlement:create", "title:read"]);
    let reverses = kit.member(&["settlement:delete", "title:read"]);
    let returns = kit.member(&["settlement:delete", "title:read", "transaction:read"]);

    for actor in [&key, &assistant, &reverses] {
        let result = use_credit(&kit, actor, credit_id, &next, 100).await;
        assert_eq!(code_of(result), "forbidden");
    }
    let entry = use_credit(&kit, &settles, credit_id, &next, 100)
        .await
        .unwrap();
    for actor in [&key, &assistant, &settles] {
        assert_eq!(code_of(undo_move(&kit, actor, &entry).await), "forbidden");
        assert_eq!(code_of(give_back(actor).await), "forbidden");
    }
    assert_eq!(code_of(undo_move(&kit, &reverses, &entry).await), "ok");
    assert_eq!(code_of(give_back(&reverses).await), "forbidden");
    assert_eq!(code_of(give_back(&returns).await), "refund_proof_required");
}

#[tokio::test]
async fn a_return_is_offered_only_to_who_will_see_it_to_undo_it() {
    let kit = Kit::new();
    let (_, next) = credited(&kit, 5_000).await;

    for (granted, offered) in [
        (&["settlement:delete", "title:read"][..], false),
        (&["title:read", "transaction:read"], false),
        (
            &["settlement:delete", "title:read", "transaction:read"],
            true,
        ),
    ] {
        let shown = read(&kit, &kit.member(granted), &next).await;
        assert_eq!(shown.customer_credits[0].can_return, offered, "{granted:?}");
    }
}

#[tokio::test]
async fn while_the_release_has_it_off_nothing_new_is_made_and_what_was_made_is_undone() {
    let kit = Kit::new();
    let (credit_id, next) = credited(&kit, 5_000).await;
    let entry = use_credit(&kit, &kit.owner(), credit_id, &next, 100)
        .await
        .unwrap();
    let account = kit.account("Banco", 0);

    let used = UseCreditUseCase::new(kit.repositories.clone())
        .without_credit()
        .handle(
            &kit.owner(),
            UseCreditRequest {
                credit_id,
                title_id: next.id(),
                version: version(&kit, &next),
                amount: 100,
            },
        )
        .await;
    let returned = ReturnCreditUseCase::new(kit.repositories.clone())
        .without_credit()
        .handle(&kit.owner(), return_request(credit_id, account.id(), 100))
        .await;

    assert_eq!(code_of(used), "customer_credit_unavailable");
    assert_eq!(code_of(returned), "customer_credit_unavailable");
    assert_eq!(code_of(undo_move(&kit, &kit.owner(), &entry).await), "ok");
}

#[tokio::test]
async fn a_closed_month_refuses_the_use_its_undoing_and_the_return() {
    let kit = Kit::new();
    let (credit_id, next) = credited(&kit, 5_000).await;
    let entry = use_credit(&kit, &kit.owner(), credit_id, &next, 100)
        .await
        .unwrap();
    let account = kit.account("Banco", 0);
    kit.store
        .close_month(kit.company_id, first_of_month(today()));
    kit.store
        .close_period(kit.company_id, account.id(), date("2026-04-01"));

    let used = use_credit(&kit, &kit.owner(), credit_id, &next, 100).await;
    let returned = ReturnCreditUseCase::new(kit.repositories.clone())
        .handle(&kit.owner(), return_request(credit_id, account.id(), 100))
        .await;

    assert_eq!(code_of(used), "period_closed");
    assert_eq!(code_of(returned), "period_closed");
    let undone = undo_move(&kit, &kit.owner(), &entry).await;
    assert_eq!(code_of(undone), "period_closed");
    assert_eq!(open(&kit, &next), 4_900);
}

#[tokio::test]
async fn a_return_is_not_dated_before_the_money_came_in_nor_after_today() {
    let kit = Kit::new();
    let (credit_id, _) = credited(&kit, 100).await;
    let account = kit.account("Banco", 0);

    for returned_on in [date("2026-04-09"), today() + chrono::Duration::days(1)] {
        let result = ReturnCreditUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                ReturnCreditRequest {
                    returned_on,
                    ..return_request(credit_id, account.id(), 100)
                },
            )
            .await;
        assert_eq!(code_of(result), "returned_on");
    }
}

#[tokio::test]
async fn a_payroll_bill_does_not_exist_for_who_may_not_see_the_pay() {
    let kit = Kit::new();
    let (credit_id, _) = credited(&kit, 5_000).await;
    let payroll = bill(
        &kit,
        TitleKind::Receivable,
        TitleOrigin::EmployeePayment(Uuid::now_v7()),
        1_000,
    );
    let commits = kit.store.commits();
    let without_pay = kit.member(&["settlement:create", "title:read", WITHOUT_PAY]);
    let clerk = kit.member(&["settlement:create", "title:read"]);

    let hidden = use_credit(&kit, &without_pay, credit_id, &payroll, 100).await;

    assert!(matches!(hidden, Err(UseCaseError::NotFound("title"))));
    assert_eq!(kit.store.commits(), commits);
    use_credit(&kit, &clerk, credit_id, &payroll, 100)
        .await
        .unwrap();
}

#[tokio::test]
async fn another_company_neither_uses_returns_nor_undoes_the_credit() {
    let kit = Kit::new();
    let (credit_id, next) = credited(&kit, 5_000).await;
    let entry = use_credit(&kit, &kit.owner(), credit_id, &next, 100)
        .await
        .unwrap();
    let account = kit.account("Banco", 0);
    let stranger = crate::application::usecases::fixtures::owner(Uuid::now_v7());
    let commits = kit.store.commits();

    let used = use_credit(&kit, &stranger, credit_id, &next, 100).await;
    let returned = ReturnCreditUseCase::new(kit.repositories.clone())
        .handle(&stranger, return_request(credit_id, account.id(), 100))
        .await;

    assert_eq!(code_of(used), "not_found");
    assert_eq!(code_of(returned), "not_found");
    assert_eq!(
        code_of(undo_move(&kit, &stranger, &entry).await),
        "not_found"
    );
    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn the_payment_made_with_a_credit_is_reversed_only_in_the_credit() {
    let kit = Kit::new();
    let (credit_id, next) = credited(&kit, 5_000).await;
    use_credit(&kit, &kit.owner(), credit_id, &next, 100)
        .await
        .unwrap();
    let settlement_id = {
        let state = kit.store.state();
        let used = state.settlements.iter();
        used.filter(|settlement| settlement.title_id() == next.id())
            .map(|settlement| settlement.id())
            .next()
            .unwrap()
    };

    let result = RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            RemoveSettlementRequest {
                id: settlement_id,
                reason: UNDONE.to_string(),
            },
        )
        .await;

    assert_eq!(code(result.map(|_| ())), "settlement_of_customer_credit");
    assert_eq!(open(&kit, &next), 4_900);
}

#[tokio::test]
async fn a_use_undone_after_its_sale_was_undone_retires_the_bill() {
    let kit = Kit::new();
    let (credit_id, _) = credited(&kit, 100).await;
    let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
    let sold = bill(
        &kit,
        TitleKind::Receivable,
        TitleOrigin::Sale(sale.id()),
        5_000,
    );
    let entry = use_credit(&kit, &kit.owner(), credit_id, &sold, 100)
        .await
        .unwrap();
    kit.store.seed(|state| state.sales[0].undo(true));

    undo_move(&kit, &kit.owner(), &entry).await.unwrap();

    assert_eq!(open(&kit, &sold), 0);
    let state = kit.store.state();
    let stored = state.titles.iter().find(|title| title.id() == sold.id());
    assert!(stored.unwrap().is_reversed());
}
