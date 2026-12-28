use shared_kernel::value_objects::MovementKind;
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::reallocation::LineRequest;
use super::set_allocations::{SetSaleAllocationsRequest, SetSaleAllocationsUseCase};
use super::suggestion::{SuggestAllocationsRequest, SuggestAllocationsUseCase};
use crate::application::usecases::fixtures::{Kit, date, moment};
use crate::enterprise::entities::contract::{Contract, ContractTerms};
use crate::enterprise::entities::sale::{Sale, SaleDraft};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::allocation::AllocationLine;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const SACK_GRAMS: i64 = 60_000;

fn grams(hundredths_of_sack: i64) -> i64 {
    hundredths_of_sack * SACK_GRAMS / 100
}

fn corn_contract(kit: &Kit, number: &str, capacity: i64, price_per_sack: i64) -> Contract {
    let contract = Contract::new(
        kit.company_id,
        ContractTerms {
            kind: ContractKind::Sale,
            partner_id: kit.buyer,
            product_id: kit.corn.id,
            harvest_id: kit.corn_harvest.id,
            quantity: Some(capacity),
            agreed_value: None,
            pricing: Pricing::Fixed(price_per_sack),
            premium: None,
            payment_modality: PaymentModality::OnDelivery,
            payment_term_days: None,
            payment_due_on: None,
            delivery_from: date("2026-01-01"),
            delivery_until: date("2026-12-31"),
            notes: None,
        },
    )
    .unwrap();
    kit.store
        .seed(|state| state.contracts.push(contract.clone()));
    kit.numbered(contract, number)
}

fn corn_sale(kit: &Kit, quantity: i64) -> Sale {
    let sale = Sale::new(SaleDraft {
        company_id: kit.company_id,
        movement_id: Uuid::now_v7(),
        movement_kind: MovementKind::Exit,
        ticket_id: None,
        buyer_id: Some(kit.buyer),
        product_id: kit.corn.id,
        quantity,
        occurred_at: moment("2026-05-10T15:00:00Z"),
        harvest_id: Some(kit.corn_harvest.id),
    })
    .unwrap();
    kit.store.seed(|state| state.sales.push(sale.clone()));
    sale
}

fn line(contract: &Contract, quantity: i64) -> LineRequest {
    LineRequest {
        contract_id: contract.id(),
        quantity,
    }
}

fn request(sale: &Sale, allocations: Vec<LineRequest>) -> SetSaleAllocationsRequest {
    SetSaleAllocationsRequest {
        id: sale.id(),
        version: sale.version(),
        allocations,
        remainder_price_per_sack: None,
        confirm_over_contract: false,
        confirm_end_allocations: false,
        correction: None,
    }
}

async fn set(kit: &Kit, request: SetSaleAllocationsRequest) -> Result<Sale, UseCaseError> {
    SetSaleAllocationsUseCase::new(
        kit.repositories.clone(),
        kit.ports.clone(),
        kit.fiscal_notes.clone(),
    )
    .handle(&kit.owner(), request)
    .await
    .map(|response| response.data)
}

async fn suggested(kit: &Kit, sale: &Sale) -> Vec<AllocationLine> {
    SuggestAllocationsUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), SuggestAllocationsRequest { id: sale.id() })
        .await
        .unwrap()
        .lines
}

fn as_requests(lines: &[AllocationLine]) -> Vec<LineRequest> {
    lines
        .iter()
        .map(|line| LineRequest {
            contract_id: line.target_id,
            quantity: line.quantity,
        })
        .collect()
}

fn receivable(kit: &Kit, sale: &Sale, contract: &Contract) -> Title {
    let share = sale.allocation_of(contract.id()).unwrap().id();
    kit.store
        .live_titles()
        .into_iter()
        .find(|title| title.origin() == TitleOrigin::SaleAllocation(share))
        .unwrap()
}

async fn delivered(kit: &Kit, contract: &Contract) -> i64 {
    kit.repositories
        .contracts
        .totals(kit.company_id, &[contract.id()])
        .await
        .unwrap()
        .get(&contract.id())
        .map_or(0, |totals| totals.delivered)
}

fn assert_saved_exactly(sale: &Sale, ticket: i64, parts: &[(&Contract, i64)]) {
    let saved: Vec<(Uuid, i64)> = sale
        .allocations()
        .active()
        .iter()
        .map(|allocation| (allocation.target_id(), allocation.quantity()))
        .collect();
    let expected: Vec<(Uuid, i64)> = parts
        .iter()
        .map(|(contract, quantity)| (contract.id(), *quantity))
        .collect();
    assert_eq!(saved, expected);
    assert_eq!(
        saved.iter().map(|(_, quantity)| quantity).sum::<i64>(),
        ticket
    );
    assert_eq!(sale.unallocated_quantity(), 0);
    assert_eq!(sale.status(), CommercialStatus::Priced);
}

#[tokio::test]
async fn a_put_splits_a_load_of_non_whole_sacks_between_two_contracts() {
    let kit = Kit::new();
    let c051 = corn_contract(&kit, "051", grams(31_227), 6_000);
    let c052 = corn_contract(&kit, "052", grams(14_086), 6_100);
    let sale = corn_sale(&kit, grams(31_227) + grams(14_086));
    assert_eq!(sale.quantity(), 27_187_800);

    let saved = set(
        &kit,
        request(&sale, vec![line(&c051, 18_736_200), line(&c052, 8_451_600)]),
    )
    .await
    .unwrap();

    assert_saved_exactly(
        &saved,
        27_187_800,
        &[(&c051, 18_736_200), (&c052, 8_451_600)],
    );
    assert_eq!(delivered(&kit, &c051).await, 18_736_200);
    assert_eq!(delivered(&kit, &c052).await, 8_451_600);
    assert_eq!(receivable(&kit, &saved, &c051).amount(), 1_873_620);
    assert_eq!(receivable(&kit, &saved, &c052).amount(), 859_246);
}

#[tokio::test]
async fn the_suggestion_fills_the_older_contract_then_the_newer_and_its_lines_save_unchanged() {
    let kit = Kit::new();
    let c051 = corn_contract(&kit, "051", grams(31_227), 6_000);
    let c052 = corn_contract(&kit, "052", grams(30_000), 6_100);
    let sale = corn_sale(&kit, grams(31_227) + grams(14_086));

    let lines = suggested(&kit, &sale).await;

    assert_eq!(
        lines,
        vec![
            AllocationLine {
                target_id: c051.id(),
                quantity: 18_736_200
            },
            AllocationLine {
                target_id: c052.id(),
                quantity: 8_451_600
            },
        ]
    );
    let saved = set(&kit, request(&sale, as_requests(&lines)))
        .await
        .unwrap();
    assert_saved_exactly(
        &saved,
        27_187_800,
        &[(&c051, 18_736_200), (&c052, 8_451_600)],
    );
}

#[tokio::test]
async fn the_rest_stays_pending_when_the_load_is_heavier_than_the_parts() {
    let kit = Kit::new();
    let c051 = corn_contract(&kit, "051", grams(31_227), 6_000);
    let c052 = corn_contract(&kit, "052", grams(14_086), 6_100);
    let sale = corn_sale(&kit, grams(31_227) + grams(14_086) + grams(100));

    let saved = set(
        &kit,
        request(&sale, vec![line(&c051, 18_736_200), line(&c052, 8_451_600)]),
    )
    .await
    .unwrap();

    assert_eq!(saved.unallocated_quantity(), 60_000);
    assert_ne!(saved.status(), CommercialStatus::Priced);
}

#[tokio::test]
async fn each_part_takes_its_contract_price_without_averaging() {
    let kit = Kit::new();
    let c053 = corn_contract(&kit, "053", grams(75_800), 6_250);
    let c052 = corn_contract(&kit, "052", grams(3_400), 6_400);
    let sale = corn_sale(&kit, grams(75_800) + grams(3_400));
    assert_eq!(sale.quantity(), 47_520_000);

    let saved = set(
        &kit,
        request(&sale, vec![line(&c053, 45_480_000), line(&c052, 2_040_000)]),
    )
    .await
    .unwrap();

    assert_saved_exactly(
        &saved,
        47_520_000,
        &[(&c053, 45_480_000), (&c052, 2_040_000)],
    );
    let first = receivable(&kit, &saved, &c053);
    let second = receivable(&kit, &saved, &c052);
    assert_eq!(first.amount(), 4_737_500);
    assert_eq!(second.amount(), 217_600);
    assert_eq!(first.amount() + second.amount(), 4_955_100);
    assert_eq!(delivered(&kit, &c053).await, 45_480_000);
    assert_eq!(delivered(&kit, &c052).await, 2_040_000);
}

#[tokio::test]
async fn the_next_load_takes_only_what_the_last_one_left_of_a_shared_contract() {
    let kit = Kit::new();
    let c051 = corn_contract(&kit, "051", grams(31_227), 6_000);
    let c052 = corn_contract(&kit, "052", grams(14_086) + grams(3_400), 6_400);
    let c053 = corn_contract(&kit, "053", grams(75_800), 6_250);
    let first = corn_sale(&kit, grams(31_227) + grams(14_086));
    let first_lines = suggested(&kit, &first).await;
    set(&kit, request(&first, as_requests(&first_lines)))
        .await
        .unwrap();
    let second = corn_sale(&kit, grams(75_800) + grams(3_400));

    let lines = suggested(&kit, &second).await;

    assert_eq!(
        lines,
        vec![
            AllocationLine {
                target_id: c052.id(),
                quantity: 2_040_000
            },
            AllocationLine {
                target_id: c053.id(),
                quantity: 45_480_000
            },
        ]
    );
    assert_eq!(c051.quantity(), Some(18_736_200));
    let saved = set(&kit, request(&second, as_requests(&lines)))
        .await
        .unwrap();
    assert_saved_exactly(
        &saved,
        47_520_000,
        &[(&c052, 2_040_000), (&c053, 45_480_000)],
    );
    assert_eq!(receivable(&kit, &saved, &c052).amount(), 217_600);
    assert_eq!(receivable(&kit, &saved, &c053).amount(), 4_737_500);
    assert_eq!(delivered(&kit, &c052).await, 8_451_600 + 2_040_000);
}

#[tokio::test]
async fn a_part_past_what_its_contract_still_lacks_needs_the_confirmation() {
    let kit = Kit::new();
    let c052 = corn_contract(&kit, "052", grams(16_000), 6_400);
    let c053 = corn_contract(&kit, "053", grams(75_800), 6_250);
    let first = corn_sale(&kit, grams(14_086));
    set(&kit, request(&first, vec![line(&c052, 8_451_600)]))
        .await
        .unwrap();
    let second = corn_sale(&kit, grams(75_800) + grams(3_400));
    let lines = vec![line(&c053, 45_480_000), line(&c052, 2_040_000)];

    let refused = set(&kit, request(&second, lines.clone())).await;

    let Err(UseCaseError::Detailed(detailed)) = refused else {
        panic!("expected allocation_over_contract, got {refused:?}");
    };
    assert_eq!(detailed.code, "allocation_over_contract");
    assert_eq!(detailed.over_contract[0].contract_id, c052.id());
    assert_eq!(
        detailed.over_contract[0].excess,
        8_451_600 + 2_040_000 - grams(16_000)
    );

    let saved = set(
        &kit,
        SetSaleAllocationsRequest {
            confirm_over_contract: true,
            ..request(&second, lines)
        },
    )
    .await
    .unwrap();
    assert_eq!(saved.allocations().active().len(), 2);
}

#[tokio::test]
#[ignore = "B4 suggestion takes only the sale id: it cannot be told to fill a newer contract before an older one (AC-30)"]
async fn the_suggestion_follows_a_chosen_order_when_the_second_contract_is_the_older() {
    let kit = Kit::new();
    let c052 = corn_contract(&kit, "052", grams(10_000), 6_400);
    let c053 = corn_contract(&kit, "053", grams(75_800), 6_250);
    let sale = corn_sale(&kit, grams(75_800) + grams(3_400));

    let lines = suggested(&kit, &sale).await;

    assert_eq!(
        lines,
        vec![
            AllocationLine {
                target_id: c053.id(),
                quantity: 45_480_000
            },
            AllocationLine {
                target_id: c052.id(),
                quantity: 2_040_000
            },
        ]
    );
}

#[tokio::test]
async fn a_put_splits_a_load_in_three_parts_with_each_contracts_price() {
    let kit = Kit::new();
    let c054 = corn_contract(&kit, "054", grams(13_200), 6_200);
    let c055 = corn_contract(&kit, "055", grams(17_134), 6_250);
    let c056 = corn_contract(&kit, "056", grams(54_207), 6_300);
    let total = grams(13_200) + grams(17_134) + grams(54_207);
    let sale = corn_sale(&kit, total);
    assert_eq!(total, 50_724_600);

    let saved = set(
        &kit,
        request(
            &sale,
            vec![
                line(&c054, 7_920_000),
                line(&c055, 10_280_400),
                line(&c056, 32_524_200),
            ],
        ),
    )
    .await
    .unwrap();

    assert_saved_exactly(
        &saved,
        50_724_600,
        &[(&c054, 7_920_000), (&c055, 10_280_400), (&c056, 32_524_200)],
    );
    assert_eq!(receivable(&kit, &saved, &c054).amount(), 818_400);
    assert_eq!(receivable(&kit, &saved, &c055).amount(), 1_070_875);
    assert_eq!(receivable(&kit, &saved, &c056).amount(), 3_415_041);
}

#[tokio::test]
async fn the_suggestion_fills_three_contracts_in_order_and_its_lines_save_unchanged() {
    let kit = Kit::new();
    let c054 = corn_contract(&kit, "054", grams(13_200), 6_200);
    let c055 = corn_contract(&kit, "055", grams(17_134), 6_250);
    let c056 = corn_contract(&kit, "056", grams(80_000), 6_300);
    let sale = corn_sale(&kit, grams(13_200) + grams(17_134) + grams(54_207));

    let lines = suggested(&kit, &sale).await;

    assert_eq!(
        lines,
        vec![
            AllocationLine {
                target_id: c054.id(),
                quantity: 7_920_000
            },
            AllocationLine {
                target_id: c055.id(),
                quantity: 10_280_400
            },
            AllocationLine {
                target_id: c056.id(),
                quantity: 32_524_200
            },
        ]
    );
    let saved = set(&kit, request(&sale, as_requests(&lines)))
        .await
        .unwrap();
    assert_saved_exactly(
        &saved,
        50_724_600,
        &[(&c054, 7_920_000), (&c055, 10_280_400), (&c056, 32_524_200)],
    );
}

#[tokio::test]
async fn parts_converted_from_sacks_past_the_net_weight_leave_the_last_one_with_what_remains() {
    let kit = Kit::new();
    let c051 = corn_contract(&kit, "051", grams(31_227), 6_000);
    let c052 = corn_contract(&kit, "052", grams(14_086), 6_100);
    let net_weight = grams(31_227) + grams(14_086) - 200;
    let sale = corn_sale(&kit, net_weight);

    let refused = set(
        &kit,
        request(
            &sale,
            vec![line(&c051, grams(31_227)), line(&c052, grams(14_086))],
        ),
    )
    .await;
    let lines = suggested(&kit, &sale).await;
    let saved = set(&kit, request(&sale, as_requests(&lines)))
        .await
        .unwrap();

    assert!(matches!(
        refused,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "allocation_exceeds_sale",
            ..
        }))
    ));
    assert_saved_exactly(
        &saved,
        net_weight,
        &[(&c051, 18_736_200), (&c052, 8_451_400)],
    );
    assert_eq!(delivered(&kit, &c052).await, 8_451_400);
}

fn by_value(kit: &Kit, number: &str, pricing: Pricing) -> Contract {
    let contract = corn_contract(kit, number, grams(100_000), 6_300).by_value(9_000_000);
    let contract = if pricing == Pricing::BoardPrice {
        contract.at_board_price(200)
    } else {
        contract
    };
    kit.store.seed(|state| {
        state
            .contracts
            .retain(|stored| stored.id() != contract.id());
        state.contracts.push(contract.clone());
    });
    contract
}

#[tokio::test]
async fn a_part_of_a_load_never_goes_to_a_contract_by_value() {
    for pricing in [Pricing::Fixed(6_300), Pricing::BoardPrice] {
        let kit = Kit::new();
        let c061 = by_value(&kit, "061", pricing);
        let c062 = corn_contract(&kit, "062", grams(80_000), 6_000);
        let sale = corn_sale(&kit, grams(50_000));

        let split = set(
            &kit,
            request(
                &sale,
                vec![line(&c062, grams(30_000)), line(&c061, grams(20_000))],
            ),
        )
        .await;
        let alone = set(&kit, request(&sale, vec![line(&c061, grams(20_000))])).await;

        for (refused, field) in [
            (split, "allocations[1].quantity"),
            (alone, "allocations[0].quantity"),
        ] {
            let Err(UseCaseError::Detailed(detailed)) = refused else {
                panic!("expected contract_by_value_part, got {refused:?}");
            };
            assert_eq!(detailed.code, "contract_by_value_part");
            assert_eq!(detailed.field.as_deref(), Some(field));
            assert_eq!(
                detailed.message,
                "O contrato 061 é por valor e só recebe a carga inteira. Para dividir esta carga, use contratos por quantidade."
            );
        }
        assert!(kit.store.live_titles().is_empty());
        assert!(kit.store.actions().is_empty());
    }
}

#[tokio::test]
async fn a_whole_load_on_a_contract_by_value_takes_the_lousa_of_its_moment() {
    let kit = Kit::new();
    let c061 = by_value(&kit, "061", Pricing::BoardPrice);
    let lousa = kit.board_price(kit.corn.id, "2026-05-10T12:00:00Z", 6_300);
    let sale = corn_sale(&kit, grams(50_000));

    let saved = set(&kit, request(&sale, vec![line(&c061, sale.quantity())]))
        .await
        .unwrap();

    assert_saved_exactly(&saved, sale.quantity(), &[(&c061, grams(50_000))]);
    assert_eq!(saved.contract_id(), Some(c061.id()));
    assert_eq!(saved.items().len(), 1);
    assert_eq!(saved.items()[0].board_price_id(), Some(lousa.id()));
    assert_eq!(saved.items()[0].price_per_sack(), Some(6_500));
    assert_eq!(receivable(&kit, &saved, &c061).amount(), 3_250_000);
    assert_eq!(kit.store.live_titles().len(), 1);
}

#[tokio::test]
async fn the_suggestion_leaves_a_contract_by_value_out() {
    let kit = Kit::new();
    by_value(&kit, "061", Pricing::Fixed(6_300));
    let c062 = corn_contract(&kit, "062", grams(80_000), 6_000);
    let sale = corn_sale(&kit, grams(50_000));

    let lines = suggested(&kit, &sale).await;

    assert_eq!(
        lines,
        vec![AllocationLine {
            target_id: c062.id(),
            quantity: grams(50_000)
        }]
    );
}
