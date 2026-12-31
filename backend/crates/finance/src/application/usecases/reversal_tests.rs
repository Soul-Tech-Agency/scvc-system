use shared_kernel::{DomainError, PageRequest, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::brokerage::{
    Book, BrokeragePatch, change_brokerage, sale_commission_origins, undo, write_books,
};
use super::fixation::remove::{RemoveFixationRequest, RemoveFixationUseCase};
use super::fixtures::{Kit, date};
use super::not_charged::origin_guard::testing::not_charge;
use super::reversal::{asked_by, caused_by_event, reverse_title};
use super::sale::cancel::{CancelSaleRequest, CancelSaleUseCase};
use super::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
use crate::application::repositories::traits::commission_repository::CommissionFilter;
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::enterprise::entities::commission_reversal::BrokerDebitProposal;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::title::{
    InstallmentDraft, Title, TitleDraft, title_has_settlements,
};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::commission_rate::CommissionRate;
use crate::enterprise::value_objects::commission_status::CommissionStatus;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub(super) fn to_be_fixed(kit: &Kit) -> Contract {
    kit.contract(
        ContractKind::Sale,
        2_000,
        Pricing::ToBeFixed,
        PaymentModality::OnFixation,
        None,
        None,
    )
}

async fn update(
    kit: &Kit,
    sale: &Sale,
    contract: Option<&Contract>,
    price_per_sack: Option<i64>,
) -> Result<Sale, UseCaseError> {
    UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdateSaleRequest {
                id: sale.id(),
                buyer_id: None,
                price_per_sack,
                contract_id: contract.map(Contract::id),
                version: None,
                confirm_end_allocations: None,
                confirm_over_contract: None,
                due_on: None,
            },
        )
        .await
        .map(|response| response.data)
}

pub(super) async fn delivered(kit: &Kit, contract: &Contract, sacks_count: i64) -> Sale {
    let sale = kit.sale(kit.buyer, sacks_count, "2026-03-10T15:00:00Z");
    update(kit, &sale, Some(contract), None).await.unwrap()
}

pub(super) async fn cancel(kit: &Kit, sale: &Sale) -> Result<Sale, UseCaseError> {
    CancelSaleUseCase::new(kit.repositories.clone())
        .handle(&kit.owner(), CancelSaleRequest { id: sale.id() })
        .await
        .map(|response| response.data)
}

#[tokio::test]
async fn an_event_is_dated_when_it_happened_while_its_month_is_open() {
    let kit = Kit::new();
    kit.store.close_month(Uuid::now_v7(), date("2026-03-01"));

    let cause = caused_by_event(
        &kit.repositories,
        kit.company_id,
        ReversalReason::TicketReversed,
        date("2026-03-20"),
    )
    .await
    .unwrap();

    assert_eq!(cause.settled_on, date("2026-03-20"));
    assert!(!cause.month_closed);
    assert_eq!(cause.created_by, None);
}

#[tokio::test]
async fn an_event_of_a_closed_month_moves_to_the_first_open_month_and_says_so() {
    let kit = Kit::new();
    for month in ["2026-03-01", "2026-04-01", "2026-06-01"] {
        kit.store.close_month(kit.company_id, date(month));
    }

    let cause = caused_by_event(
        &kit.repositories,
        kit.company_id,
        ReversalReason::TicketReversed,
        date("2026-03-20"),
    )
    .await
    .unwrap();

    assert_eq!(cause.settled_on, date("2026-05-01"));
    assert_eq!(
        cause.text(),
        "Ticket estornado (mês fechado: lançado em 01/05/2026)"
    );
}

#[tokio::test]
async fn pricing_again_after_a_reversal_leaves_one_active_receivable_numbered_after_it() {
    let kit = Kit::new();
    let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
    let origin = TitleOrigin::Sale(sale.id());
    let first = Title::new(TitleDraft {
        company_id: kit.company_id,
        kind: TitleKind::Receivable,
        partner_id: Some(kit.buyer),
        description: "Venda de Soja",
        category_id: kit.income().id(),
        origin,
        installments: vec![InstallmentDraft {
            due_on: today(),
            amount: 600_000,
        }],
    })
    .unwrap();
    let mut changes = Changes::default();
    reverse_title(
        first,
        asked_by(&kit.owner(), ReversalReason::RemainderRepriced),
        Some(sale.id()),
        None,
        &mut changes,
    )
    .unwrap();
    kit.store.seed(|state| {
        state
            .titles
            .extend(changes.titles.iter().map(|title| title.entity().clone()));
        state
            .offsets
            .extend(changes.offsets.iter().map(|offset| offset.entity().clone()));
        state.settlements.extend(
            changes
                .settlements
                .iter()
                .map(|settlement| settlement.entity().clone()),
        );
    });

    update(&kit, &sale, None, Some(6_500)).await.unwrap();

    let titles = &kit.repositories.titles;
    let active = titles.by_origins(kit.company_id, &[origin]).await.unwrap();
    let every = titles
        .by_origins_with_history(kit.company_id, &[origin])
        .await
        .unwrap();
    assert_eq!(active.len(), 1);
    assert_eq!((active[0].amount(), active[0].origin_seq()), (650_000, 2));
    assert_eq!(every.len(), 2);
    assert!(every[0].is_reversed());
    assert!(kit.store.state().transactions.is_empty());
}

#[tokio::test]
async fn canceling_a_sale_reverses_its_share_of_a_fixations_receivable() {
    let kit = Kit::new();
    let contract = to_be_fixed(&kit);
    let fixation = kit.fixation(&contract, 600, 13_000, "2026-03-10");
    let sale = delivered(&kit, &contract, 900).await;

    cancel(&kit, &sale).await.unwrap();

    let title = kit.store.live_titles()[0].clone();
    assert_eq!(title.origin(), TitleOrigin::Fixation(fixation.id()));
    assert_eq!((title.amount(), title.open_amount()), (7_800_000, 0));
    assert!(!title.is_reversed());
    let action = kit.store.actions().last().unwrap().clone();
    let reversal = &action.after.as_ref().unwrap()["reversals"][0];
    assert_eq!(reversal["reason_code"], "fixation_released");
    assert_eq!(reversal["amount"], 7_800_000);
    assert_eq!(reversal["sale_id"], sale.id().to_string());
    assert_eq!(reversal["settlements"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_fixation_released_takes_the_next_sale_on_the_same_receivable() {
    let kit = Kit::new();
    let contract = to_be_fixed(&kit);
    kit.fixation(&contract, 600, 13_000, "2026-03-10");
    let sale = delivered(&kit, &contract, 900).await;
    cancel(&kit, &sale).await.unwrap();

    delivered(&kit, &contract, 100).await;

    let titles = kit.store.live_titles();
    assert_eq!(titles.len(), 1);
    assert_eq!(titles[0].amount(), 9_100_000);
    assert_eq!(titles[0].open_amount(), 1_300_000);
}

#[tokio::test]
async fn a_sale_whose_receivable_was_received_is_not_canceled() {
    let kit = Kit::new();
    let contract = to_be_fixed(&kit);
    kit.fixation(&contract, 600, 13_000, "2026-03-10");
    let sale = delivered(&kit, &contract, 900).await;
    kit.pay(&kit.store.live_titles()[0], 1);
    let commits = kit.store.commits();

    let refused = cancel(&kit, &sale).await;

    let refused = refused.map(|_| ()).unwrap_err();
    assert_eq!(refused.to_string(), title_has_settlements().to_string());
    assert!(matches!(
        refused,
        UseCaseError::Domain(DomainError::Rule {
            code: "title_has_settlements",
            ..
        })
    ));
    assert_eq!(kit.store.commits(), commits);
    assert!(kit.store.state().offsets.is_empty());
}

#[tokio::test]
async fn a_member_cannot_reverse_money_in_a_closed_month() {
    let kit = Kit::new();
    let contract = to_be_fixed(&kit);
    kit.fixation(&contract, 600, 13_000, "2026-03-10");
    let sale = delivered(&kit, &contract, 900).await;
    let plain = kit.sale(kit.buyer, 10, "2026-03-10T15:00:00Z");
    kit.store.close_month(kit.company_id, today());

    let refused = cancel(&kit, &sale).await;

    assert!(matches!(refused, Err(UseCaseError::PeriodClosed { .. })));
    assert!(kit.store.state().offsets.is_empty());
    cancel(&kit, &plain).await.unwrap();
}

#[tokio::test]
async fn a_fixation_whose_loads_were_all_undone_goes_and_its_receivable_stays() {
    let kit = Kit::new();
    let contract = to_be_fixed(&kit);
    let fixation = kit.fixation(&contract, 600, 13_000, "2026-03-10");
    let sale = delivered(&kit, &contract, 900).await;
    cancel(&kit, &sale).await.unwrap();

    RemoveFixationUseCase::new(
        kit.repositories.clone(),
        kit.ports.clone(),
        kit.fiscal_notes.clone(),
    )
    .handle(
        &kit.owner(),
        RemoveFixationRequest {
            id: fixation.id(),
            reason: None,
        },
    )
    .await
    .unwrap();

    assert!(kit.store.state().fixations.is_empty());
    let receivable = kit
        .store
        .live_titles()
        .into_iter()
        .find(|title| title.origin() == TitleOrigin::Fixation(fixation.id()))
        .unwrap();
    assert_eq!(receivable.open_amount(), 0);
}

#[tokio::test]
async fn the_audit_says_what_the_payable_was_and_became() {
    let kit = Kit::new();
    let contract = to_be_fixed(&kit);
    let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
    delivered(&kit, &contract, 500).await;
    let sale = delivered(&kit, &contract, 300).await;
    let payable = kit.broker_payable(brokerage.id()).unwrap();
    assert_eq!(payable.amount(), 8_000);

    cancel(&kit, &sale).await.unwrap();

    let action = kit.store.actions().last().unwrap().clone();
    let book = &action.after.as_ref().unwrap()["commissions"][0];
    assert_eq!(
        book["payable"],
        serde_json::json!({
            "title_id": payable.id(),
            "amount_before": 8_000,
            "amount_after": 5_000,
            "due_on_before": "2026-06-30",
            "due_on_after": "2026-06-30",
        })
    );
    assert_eq!(book["reversals"][0]["reason_code"], "sale_canceled");
    assert_eq!(book["reversals"][0]["amount"], 3_000);
    assert_eq!(book["broker_debit_proposals"], serde_json::json!([]));
}

#[tokio::test]
async fn a_debit_proposed_never_pays_the_next_commission() {
    let kit = Kit::new();
    let contract = to_be_fixed(&kit);
    let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
    let sale = delivered(&kit, &contract, 500).await;
    kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 5_000);
    cancel(&kit, &sale).await.unwrap();

    delivered(&kit, &contract, 300).await;

    let payable = kit.broker_payable(brokerage.id()).unwrap();
    assert_eq!((payable.amount(), payable.open_amount()), (8_000, 3_000));
    let state = kit.store.state();
    assert_eq!(state.broker_debit_proposals.len(), 1);
    assert_eq!(state.broker_debit_proposals[0].amount(), 5_000);
}

#[tokio::test]
async fn a_commission_the_broker_forgave_proposes_no_debit() {
    let kit = Kit::new();
    let contract = to_be_fixed(&kit);
    let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
    let sale = delivered(&kit, &contract, 500).await;
    not_charge(&kit, &kit.broker_payable(brokerage.id()).unwrap(), 5_000).await;

    cancel(&kit, &sale).await.unwrap();

    assert_eq!(kit.commissions()[0].status(), CommissionStatus::Reversed);
    let payable = kit.broker_payable(brokerage.id()).unwrap();
    assert_eq!((payable.amount(), payable.open_amount()), (5_000, 0));
    let state = kit.store.state();
    assert_eq!(state.commission_reversals.len(), 1);
    assert!(state.broker_debit_proposals.is_empty());
}

#[tokio::test]
async fn a_forgiven_and_reversed_commission_never_shows_the_next_one_as_paid() {
    let kit = Kit::new();
    let contract = to_be_fixed(&kit);
    let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
    let sale = delivered(&kit, &contract, 500).await;
    not_charge(&kit, &kit.broker_payable(brokerage.id()).unwrap(), 3_000).await;
    kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 2_000);
    cancel(&kit, &sale).await.unwrap();
    assert_eq!(kit.store.state().broker_debit_proposals[0].amount(), 2_000);

    delivered(&kit, &contract, 300).await;

    let payable = kit.broker_payable(brokerage.id()).unwrap();
    assert_eq!((payable.amount(), payable.open_amount()), (8_000, 3_000));
    let totals = kit
        .repositories
        .commissions
        .list(
            kit.company_id,
            &CommissionFilter::default(),
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap()
        .totals;
    assert_eq!(
        (totals.earned, totals.settled, totals.open),
        (3_000, 0, 3_000)
    );
}

pub(super) async fn undoing(kit: &Kit, sale: &Sale) -> Changes {
    let mut books: Vec<Book> = undo(
        &kit.repositories,
        kit.company_id,
        &sale_commission_origins(sale),
        Some(asked_by(&kit.owner(), ReversalReason::TicketReversed)),
    )
    .await
    .unwrap()
    .into_iter()
    .collect();
    for book in &mut books {
        book.reconcile().unwrap();
    }
    let mut changes = Changes::audited(kit.store.actions()[0].clone());
    write_books(&books, &mut changes);
    changes
}

#[tokio::test]
async fn two_reversals_at_once_propose_the_whole_debit_after_the_second_is_retried() {
    let kit = Kit::new();
    let contract = to_be_fixed(&kit);
    let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
    let first = delivered(&kit, &contract, 500).await;
    let second = delivered(&kit, &contract, 300).await;
    not_charge(&kit, &kit.broker_payable(brokerage.id()).unwrap(), 1_000).await;
    kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 7_000);
    let (one, other) = (undoing(&kit, &first).await, undoing(&kit, &second).await);

    kit.repositories.unit_of_work.commit(one).await.unwrap();
    let refused = kit.repositories.unit_of_work.commit(other).await;

    assert!(matches!(refused, Err(RepositoryError::Conflict(_))));
    let retried = undoing(&kit, &second).await;
    kit.repositories.unit_of_work.commit(retried).await.unwrap();
    let proposed: Vec<i64> = kit
        .store
        .state()
        .broker_debit_proposals
        .iter()
        .map(BrokerDebitProposal::amount)
        .collect();
    assert_eq!(proposed, [4_000, 3_000]);
}

#[tokio::test]
async fn a_payable_that_changed_since_the_reversal_read_it_refuses_the_proposal() {
    let kit = Kit::new();
    let contract = to_be_fixed(&kit);
    let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
    let sale = delivered(&kit, &contract, 500).await;
    kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 5_000);
    let changes = undoing(&kit, &sale).await;
    kit.store_title(&kit.broker_payable(brokerage.id()).unwrap().next_version());

    let refused = kit.repositories.unit_of_work.commit(changes).await;

    assert!(matches!(refused, Err(RepositoryError::Conflict(_))));
    assert!(kit.store.state().broker_debit_proposals.is_empty());
}

#[tokio::test]
async fn a_brokerage_with_a_reversed_commission_is_ended_and_keeps_it() {
    let kit = Kit::new();
    let contract = to_be_fixed(&kit);
    let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
    delivered(&kit, &contract, 500).await;
    let sale = delivered(&kit, &contract, 300).await;
    cancel(&kit, &sale).await.unwrap();

    let contract = kit.store.state().contracts[0].clone();
    let books = change_brokerage(
        &kit.repositories,
        &kit.ports,
        &kit.owner(),
        &contract,
        &BrokeragePatch::Remove,
        None,
    )
    .await
    .unwrap();
    let mut changes = Changes::audited(kit.store.actions()[0].clone());
    write_books(&books, &mut changes);
    kit.repositories.unit_of_work.commit(changes).await.unwrap();

    let brokerages = kit.brokerages();
    assert_eq!(brokerages.len(), 1);
    assert!(!brokerages[0].is_current());
    let commissions = kit.commissions();
    assert_eq!(commissions.len(), 1);
    assert_eq!(commissions[0].status(), CommissionStatus::Reversed);
    assert!(kit.broker_payable(brokerage.id()).is_none());
}
