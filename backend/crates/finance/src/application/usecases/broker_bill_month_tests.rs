//! The broker's bill due in a closed month (ADR 0045): an act on a delivery doesn't lower it.
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::fixation::remove::{RemoveFixationRequest, RemoveFixationUseCase};
use super::fixtures::{Kit, date, sacks};
use super::purchase::ContractInput;
use super::purchase::update::{UpdatePurchaseRequest, UpdatePurchaseUseCase};
use super::sale::cancel::{CancelSaleRequest, CancelSaleUseCase};
use super::sale::reallocation::LineRequest;
use super::sale::set_allocations::{SetSaleAllocationsRequest, SetSaleAllocationsUseCase};
use super::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
use super::undo_check::{UndoTargets, check_undo};
use crate::enterprise::entities::brokerage::Brokerage;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::title::InstallmentDraft;
use crate::enterprise::value_objects::commission_rate::CommissionRate;
use crate::enterprise::value_objects::commission_status::CommissionStatus;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;

/// The broker's bill is due in it; the deliveries are of March.
const DUE_ON: &str = "2026-01-31";
/// Where the seventh release bills what a load adds after January was closed.
const APART: &str = "2026-12-31";

fn brokered(
    kit: &Kit,
    kind: ContractKind,
    pricing: Pricing,
    rate: CommissionRate,
) -> (Contract, Brokerage) {
    let modality = if pricing.is_to_be_fixed() {
        PaymentModality::OnFixation
    } else {
        PaymentModality::OnDelivery
    };
    let contract = kit.contract(kind, 2_000, pricing, modality, None, None);
    let brokerage = kit.brokerage(&contract, rate, Some(DUE_ON));
    (contract, brokerage)
}

async fn deliver(kit: &Kit, contract: &Contract) -> Sale {
    let sale = kit.sale(kit.buyer, 500, "2026-03-10T15:00:00Z");
    UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdateSaleRequest {
                id: sale.id(),
                buyer_id: None,
                price_per_sack: None,
                contract_id: Some(contract.id()),
                due_on: None,
                version: None,
                confirm_end_allocations: None,
                confirm_over_contract: None,
            },
        )
        .await
        .unwrap()
        .data
}

async fn split(
    kit: &Kit,
    sale: &Sale,
    contract: &Contract,
    quantity: i64,
) -> Result<(), UseCaseError> {
    SetSaleAllocationsUseCase::new(
        kit.repositories.clone(),
        kit.ports.clone(),
        kit.fiscal_notes.clone(),
    )
    .handle(
        &kit.owner(),
        SetSaleAllocationsRequest {
            id: sale.id(),
            version: sale.version(),
            allocations: vec![LineRequest {
                contract_id: contract.id(),
                quantity,
            }],
            remainder_price_per_sack: None,
            confirm_over_contract: false,
            confirm_end_allocations: true,
            correction: None,
        },
    )
    .await
    .map(|_| ())
}

fn close_january(kit: &Kit) {
    kit.store.close_month(kit.company_id, date(DUE_ON));
}

fn assert_january<T>(result: Result<T, UseCaseError>) {
    assert!(matches!(
        result,
        Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-01-01")
    ));
}

fn bill(kit: &Kit, brokerage: &Brokerage) -> i64 {
    kit.broker_payable(brokerage.id()).unwrap().amount()
}

fn installments(kit: &Kit, brokerage: &Brokerage) -> Vec<(NaiveDate, i64)> {
    kit.broker_payable(brokerage.id())
        .unwrap()
        .installments()
        .iter()
        .map(|installment| (installment.due_on(), installment.amount()))
        .collect()
}

/// Two loads, the second one billed apart.
async fn billed_apart(kit: &Kit) -> (Contract, Brokerage) {
    let (contract, brokerage) = brokered(
        kit,
        ContractKind::Sale,
        Pricing::ToBeFixed,
        CommissionRate::PerSack(10),
    );
    deliver(kit, &contract).await;
    deliver(kit, &contract).await;
    let mut payable = kit.broker_payable(brokerage.id()).unwrap();
    let drafts = [DUE_ON, APART].map(|due_on| InstallmentDraft {
        due_on: date(due_on),
        amount: 5_000,
    });
    payable.revalue(drafts.into()).unwrap();
    kit.store_title(&payable);
    (contract, brokerage)
}

#[tokio::test]
async fn a_new_load_does_not_join_what_was_billed_apart_to_the_closed_month() {
    let kit = Kit::new();
    let (contract, brokerage) = billed_apart(&kit).await;
    close_january(&kit);

    deliver(&kit, &contract).await;

    assert_eq!(
        installments(&kit, &brokerage),
        [(date(DUE_ON), 5_000), (date(APART), 10_000)]
    );
}

#[tokio::test]
async fn a_load_taken_back_lowers_first_what_was_billed_apart() {
    let kit = Kit::new();
    let (_, brokerage) = billed_apart(&kit).await;
    let sale = kit.store.state().sales[0].clone();

    CancelSaleUseCase::new(kit.repositories.clone())
        .handle(&kit.owner(), CancelSaleRequest { id: sale.id() })
        .await
        .unwrap();

    assert_eq!(installments(&kit, &brokerage), [(date(DUE_ON), 5_000)]);
}

#[tokio::test]
async fn a_canceled_sale_does_not_lower_a_broker_s_bill_of_a_closed_month() {
    let kit = Kit::new();
    let (contract, brokerage) = brokered(
        &kit,
        ContractKind::Sale,
        Pricing::ToBeFixed,
        CommissionRate::PerSack(10),
    );
    deliver(&kit, &contract).await;
    let sale = kit.store.state().sales[0].clone();
    close_january(&kit);

    assert_january(
        CancelSaleUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), CancelSaleRequest { id: sale.id() })
            .await,
    );

    assert_eq!(bill(&kit, &brokerage), 5_000);
    assert_eq!(kit.commissions()[0].status(), CommissionStatus::Earned);
    assert_eq!(kit.store.state().sales, [sale]);
}

#[tokio::test]
async fn a_load_split_again_does_not_lower_a_broker_s_bill_of_a_closed_month() {
    let kit = Kit::new();
    let (contract, brokerage) = brokered(
        &kit,
        ContractKind::Sale,
        Pricing::Fixed(12_000),
        CommissionRate::PerSack(10),
    );
    let sale = kit.sale(kit.buyer, 500, "2026-03-10T15:00:00Z");
    split(&kit, &sale, &contract, sacks(400)).await.unwrap();
    let sale = kit.store.state().sales[0].clone();
    assert_eq!(bill(&kit, &brokerage), 4_000);
    close_january(&kit);

    assert_january(split(&kit, &sale, &contract, sacks(300)).await);

    assert_eq!(bill(&kit, &brokerage), 4_000);
    assert_eq!(kit.store.state().sales, [sale]);
}

#[tokio::test]
async fn a_delivery_that_only_raises_the_bill_of_a_closed_month_still_enters() {
    let kit = Kit::new();
    let (contract, brokerage) = brokered(
        &kit,
        ContractKind::Sale,
        Pricing::Fixed(12_000),
        CommissionRate::PerSack(10),
    );
    deliver(&kit, &contract).await;
    close_january(&kit);

    deliver(&kit, &contract).await;

    assert_eq!(bill(&kit, &brokerage), 10_000);
}

#[tokio::test]
async fn a_removed_fixation_does_not_lower_a_broker_s_bill_of_a_closed_month() {
    let kit = Kit::new();
    let (contract, brokerage) = brokered(
        &kit,
        ContractKind::Sale,
        Pricing::ToBeFixed,
        CommissionRate::Percentage(50),
    );
    let fixation = kit.fixation(&contract, 500, 6_500, "2026-03-12");
    deliver(&kit, &contract).await;
    assert_eq!(bill(&kit, &brokerage), 16_250);
    close_january(&kit);

    assert_january(
        RemoveFixationUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RemoveFixationRequest {
                    id: fixation.id(),
                    reason: None,
                },
            )
            .await,
    );

    assert_eq!(bill(&kit, &brokerage), 16_250);
    assert_eq!(kit.store.state().fixations.len(), 1);
}

#[tokio::test]
async fn the_stock_does_not_undo_a_delivery_whose_broker_s_bill_is_of_a_closed_month() {
    let kit = Kit::new();
    let (contract, _) = brokered(
        &kit,
        ContractKind::Purchase,
        Pricing::Fixed(6_000),
        CommissionRate::PerSack(10),
    );
    let purchase = Purchase::new(PurchaseDraft {
        company_id: kit.company_id,
        producer_id: kit.producer,
        product_id: kit.soybean.id,
        quantity: sacks(100),
        purchased_on: date("2026-03-10"),
        purchased_at: None,
        harvest_id: Some(kit.harvest.id),
    })
    .unwrap();
    kit.store
        .seed(|state| state.purchases.push(purchase.clone()));
    UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdatePurchaseRequest {
                id: purchase.id(),
                contract: Some(ContractInput {
                    contract_id: contract.id(),
                    board_price_id: None,
                }),
                ..UpdatePurchaseRequest::default()
            },
        )
        .await
        .unwrap();
    let (contract, _) = brokered(
        &kit,
        ContractKind::Sale,
        Pricing::Fixed(12_000),
        CommissionRate::PerSack(10),
    );
    let sale = deliver(&kit, &contract).await;
    let undo = |purchase_ids: Vec<Uuid>, movement_ids: Vec<Uuid>| UndoTargets {
        purchase_ids,
        movement_ids,
        ..UndoTargets::default()
    };
    let targets = [
        undo(vec![purchase.id()], Vec::new()),
        undo(Vec::new(), vec![sale.movement_id()]),
    ];
    for target in &targets {
        check_undo(&kit.repositories, &kit.owner(), target)
            .await
            .unwrap();
    }
    close_january(&kit);

    for target in &targets {
        assert_january(check_undo(&kit.repositories, &kit.owner(), target).await);
    }
}
