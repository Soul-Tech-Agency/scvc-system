use std::collections::BTreeSet;

use shared_kernel::DomainError;

use super::*;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::commercial::undo_sale;
use crate::application::usecases::fixtures::{Kit, date};
use crate::application::usecases::reversal::asked_by;
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::application::usecases::title::get::{
    GetTitleRequest, GetTitleResponse, GetTitleUseCase,
};
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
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
    if active {
        usecase = usecase.allowing_credit();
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
        .allowing_credit()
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
async fn only_a_person_who_reverses_payments_keeps_a_credit() {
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
        kit.member(&["settlement:create", "title:read"]),
        kit.owner().with_assistant_connection(Uuid::now_v7()),
        key,
    ] {
        let result = keep(&kit, &actor, &paid.settlement, true).await;

        assert_eq!(code(result), "forbidden");
        assert_nothing_changed(&kit, commits);
        let shown = read(&kit, &actor, &paid.title).await;
        assert!(shown.can_keep_as_credit.is_empty());
    }
    let member = kit.member(&["settlement:delete"]);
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

    let result = keep(&kit, &kit.owner(), &paid.settlement, CUSTOMER_CREDIT_ACTIVE).await;

    assert_eq!(code(result), "customer_credit_unavailable");
    assert_nothing_changed(&kit, commits);
    let shown = GetTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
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
    assert_eq!(shown[0].created_by_name.as_deref(), Some("Maria"));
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
        assert_eq!(shown[0].created_by_name.as_deref(), sees.then_some("Maria"));
    }
}
