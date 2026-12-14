use shared_kernel::value_objects::MovementKind;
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
use shared_kernel::UseCaseError;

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
            quantity: capacity,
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
    }
}

async fn set(kit: &Kit, request: SetSaleAllocationsRequest) -> Result<Sale, UseCaseError> {
    SetSaleAllocationsUseCase::new(kit.repositories.clone(), kit.ports.clone())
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
async fn ticket_1006_put_splits_367_34_and_164_99_sacks_between_012_and_013() {
    let kit = Kit::new();
    let c012 = corn_contract(&kit, "012", grams(36_734), 6_000);
    let c013 = corn_contract(&kit, "013", grams(16_499), 6_100);
    let sale = corn_sale(&kit, grams(36_734) + grams(16_499));
    assert_eq!(sale.quantity(), 31_939_800);

    let saved = set(
        &kit,
        request(&sale, vec![line(&c012, 22_040_400), line(&c013, 9_899_400)]),
    )
    .await
    .unwrap();

    assert_saved_exactly(
        &saved,
        31_939_800,
        &[(&c012, 22_040_400), (&c013, 9_899_400)],
    );
    assert_eq!(delivered(&kit, &c012).await, 22_040_400);
    assert_eq!(delivered(&kit, &c013).await, 9_899_400);
    assert_eq!(receivable(&kit, &saved, &c012).amount(), 2_204_040);
    assert_eq!(receivable(&kit, &saved, &c013).amount(), 1_006_439);
}

#[tokio::test]
async fn ticket_1006_suggestion_fills_012_then_013_and_the_lines_save_unchanged() {
    let kit = Kit::new();
    let c012 = corn_contract(&kit, "012", grams(36_734), 6_000);
    let c013 = corn_contract(&kit, "013", grams(30_000), 6_100);
    let sale = corn_sale(&kit, grams(36_734) + grams(16_499));

    let lines = suggested(&kit, &sale).await;

    assert_eq!(
        lines,
        vec![
            AllocationLine {
                target_id: c012.id(),
                quantity: 22_040_400
            },
            AllocationLine {
                target_id: c013.id(),
                quantity: 9_899_400
            },
        ]
    );
    let saved = set(&kit, request(&sale, as_requests(&lines)))
        .await
        .unwrap();
    assert_saved_exactly(
        &saved,
        31_939_800,
        &[(&c012, 22_040_400), (&c013, 9_899_400)],
    );
}

#[tokio::test]
async fn ticket_1006_leaves_the_rest_pending_when_the_ticket_is_heavier_than_the_parts() {
    let kit = Kit::new();
    let c012 = corn_contract(&kit, "012", grams(36_734), 6_000);
    let c013 = corn_contract(&kit, "013", grams(16_499), 6_100);
    let sale = corn_sale(&kit, grams(36_734) + grams(16_499) + grams(100));

    let saved = set(
        &kit,
        request(&sale, vec![line(&c012, 22_040_400), line(&c013, 9_899_400)]),
    )
    .await
    .unwrap();

    assert_eq!(saved.unallocated_quantity(), 60_000);
    assert_ne!(saved.status(), CommercialStatus::Priced);
}

#[tokio::test]
async fn ticket_1014_put_gives_each_part_its_contract_price_without_averaging() {
    let kit = Kit::new();
    let c014 = corn_contract(&kit, "014", grams(82_400), 6_250);
    let c013 = corn_contract(&kit, "013", grams(2_800), 6_400);
    let sale = corn_sale(&kit, grams(82_400) + grams(2_800));
    assert_eq!(sale.quantity(), 51_120_000);

    let saved = set(
        &kit,
        request(&sale, vec![line(&c014, 49_440_000), line(&c013, 1_680_000)]),
    )
    .await
    .unwrap();

    assert_saved_exactly(
        &saved,
        51_120_000,
        &[(&c014, 49_440_000), (&c013, 1_680_000)],
    );
    let first = receivable(&kit, &saved, &c014);
    let second = receivable(&kit, &saved, &c013);
    assert_eq!(first.amount(), 5_150_000);
    assert_eq!(second.amount(), 179_200);
    assert_eq!(first.amount() + second.amount(), 5_329_200);
    assert_eq!(delivered(&kit, &c014).await, 49_440_000);
    assert_eq!(delivered(&kit, &c013).await, 1_680_000);
}

#[tokio::test]
async fn ticket_1014_suggestion_after_1006_leaves_013_with_28_sacks_and_014_with_824() {
    let kit = Kit::new();
    let c012 = corn_contract(&kit, "012", grams(36_734), 6_000);
    let c013 = corn_contract(&kit, "013", grams(16_499) + grams(2_800), 6_400);
    let c014 = corn_contract(&kit, "014", grams(82_400), 6_250);
    let first = corn_sale(&kit, grams(36_734) + grams(16_499));
    let lines_1006 = suggested(&kit, &first).await;
    set(&kit, request(&first, as_requests(&lines_1006)))
        .await
        .unwrap();
    let second = corn_sale(&kit, grams(82_400) + grams(2_800));

    let lines = suggested(&kit, &second).await;

    assert_eq!(
        lines,
        vec![
            AllocationLine {
                target_id: c013.id(),
                quantity: 1_680_000
            },
            AllocationLine {
                target_id: c014.id(),
                quantity: 49_440_000
            },
        ]
    );
    assert_eq!(c012.quantity(), 22_040_400);
    let saved = set(&kit, request(&second, as_requests(&lines)))
        .await
        .unwrap();
    assert_saved_exactly(
        &saved,
        51_120_000,
        &[(&c013, 1_680_000), (&c014, 49_440_000)],
    );
    assert_eq!(receivable(&kit, &saved, &c013).amount(), 179_200);
    assert_eq!(receivable(&kit, &saved, &c014).amount(), 5_150_000);
    assert_eq!(delivered(&kit, &c013).await, 9_899_400 + 1_680_000);
}

#[tokio::test]
async fn ticket_1014_past_what_013_lacks_after_1006_needs_the_confirmation() {
    let kit = Kit::new();
    let c013 = corn_contract(&kit, "013", grams(19_000), 6_400);
    let c014 = corn_contract(&kit, "014", grams(82_400), 6_250);
    let first = corn_sale(&kit, grams(16_499));
    set(&kit, request(&first, vec![line(&c013, 9_899_400)]))
        .await
        .unwrap();
    let second = corn_sale(&kit, grams(82_400) + grams(2_800));
    let lines = vec![line(&c014, 49_440_000), line(&c013, 1_680_000)];

    let refused = set(&kit, request(&second, lines.clone())).await;

    let Err(UseCaseError::Detailed { code, keys, .. }) = refused else {
        panic!("expected allocation_over_contract, got {refused:?}");
    };
    assert_eq!(code, "allocation_over_contract");
    assert_eq!(keys.over_contract[0].contract_id, c013.id());
    assert_eq!(
        keys.over_contract[0].excess,
        9_899_400 + 1_680_000 - grams(19_000)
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
#[ignore = "B4 suggestion takes only the sale id: it cannot be told to fill 014 before 013 when 013 is the older contract (spec 1014-c, AC-30)"]
async fn ticket_1014_suggestion_in_the_order_014_then_013_when_013_is_the_older_contract() {
    let kit = Kit::new();
    let c013 = corn_contract(&kit, "013", grams(10_000), 6_400);
    let c014 = corn_contract(&kit, "014", grams(82_400), 6_250);
    let sale = corn_sale(&kit, grams(82_400) + grams(2_800));

    let lines = suggested(&kit, &sale).await;

    assert_eq!(
        lines,
        vec![
            AllocationLine {
                target_id: c014.id(),
                quantity: 49_440_000
            },
            AllocationLine {
                target_id: c013.id(),
                quantity: 1_680_000
            },
        ]
    );
}

#[tokio::test]
async fn ticket_876_put_takes_144_154_66_and_596_01_sacks_with_each_contracts_price() {
    let kit = Kit::new();
    let c008 = corn_contract(&kit, "008", grams(14_400), 6_200);
    let c009 = corn_contract(&kit, "009", grams(15_466), 6_250);
    let c010 = corn_contract(&kit, "010", grams(59_601), 6_300);
    let total = grams(14_400) + grams(15_466) + grams(59_601);
    let sale = corn_sale(&kit, total);
    assert_eq!(total, 53_680_200);

    let saved = set(
        &kit,
        request(
            &sale,
            vec![
                line(&c008, 8_640_000),
                line(&c009, 9_279_600),
                line(&c010, 35_760_600),
            ],
        ),
    )
    .await
    .unwrap();

    assert_saved_exactly(
        &saved,
        53_680_200,
        &[(&c008, 8_640_000), (&c009, 9_279_600), (&c010, 35_760_600)],
    );
    assert_eq!(receivable(&kit, &saved, &c008).amount(), 892_800);
    assert_eq!(receivable(&kit, &saved, &c009).amount(), 966_625);
    assert_eq!(receivable(&kit, &saved, &c010).amount(), 3_754_863);
}

#[tokio::test]
async fn ticket_876_suggestion_fills_008_then_009_then_010_and_the_lines_save_unchanged() {
    let kit = Kit::new();
    let c008 = corn_contract(&kit, "008", grams(14_400), 6_200);
    let c009 = corn_contract(&kit, "009", grams(15_466), 6_250);
    let c010 = corn_contract(&kit, "010", grams(80_000), 6_300);
    let sale = corn_sale(&kit, grams(14_400) + grams(15_466) + grams(59_601));

    let lines = suggested(&kit, &sale).await;

    assert_eq!(
        lines,
        vec![
            AllocationLine {
                target_id: c008.id(),
                quantity: 8_640_000
            },
            AllocationLine {
                target_id: c009.id(),
                quantity: 9_279_600
            },
            AllocationLine {
                target_id: c010.id(),
                quantity: 35_760_600
            },
        ]
    );
    let saved = set(&kit, request(&sale, as_requests(&lines)))
        .await
        .unwrap();
    assert_saved_exactly(
        &saved,
        53_680_200,
        &[(&c008, 8_640_000), (&c009, 9_279_600), (&c010, 35_760_600)],
    );
}
