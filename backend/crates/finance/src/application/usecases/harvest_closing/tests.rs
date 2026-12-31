use std::collections::BTreeSet;
use std::sync::Arc;

use shared_kernel::events::HarvestClosed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::apply_surplus_result::{
    ApplyHarvestSurplusResultRequest, ApplyHarvestSurplusResultUseCase, SurplusResult,
};
use super::close::{CloseHarvestRequest, CloseHarvestUseCase};
use super::get::{GetHarvestClosingRequest, GetHarvestClosingUseCase};
use super::list::{ListHarvestClosingsRequest, ListHarvestClosingsUseCase};
use super::preview::{PreviewHarvestClosingRequest, PreviewHarvestClosingUseCase};
use super::reopen::{ReopenHarvestClosingRequest, ReopenHarvestClosingUseCase};
use super::{ClosingInput, ClosingTicketView, ClosingView, MISSING_ENTRY, TECHNICAL_SURPLUS};
use crate::application::ports::fakes::harvest_catalog::FakeHarvestCatalog;
use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
use crate::application::ports::harvest_catalog::HarvestInfo;
use crate::application::ports::ticket_directory::RefusedExit;
use crate::application::usecases::fixtures::{
    Kit, PARTNER_NAMES, date, decode, inbox, moment, sacks,
};
use crate::application::usecases::harvest_position::{
    HarvestPositionRequest, HarvestPositionUseCase,
};
use crate::enterprise::entities::harvest_closing::RefusedLoad;
use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft, SpotPrice};
use crate::enterprise::entities::settings::Settings;
use crate::enterprise::value_objects::calendar::{date_of, format_date};
use crate::enterprise::value_objects::closing_status::ClosingStatus;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::owner_group::OwnerGroup;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::surplus_status::SurplusStatus;

const OWNER_NAME: &str = "Magno Antonio Moreira Lemos";

struct Example {
    kit: Kit,
    owner: Actor,
    ticket_1201: Uuid,
    ticket_1202: Uuid,
    magno: Uuid,
    clovito: Uuid,
    pedro: Uuid,
}

/// A kit whose harvest's product, `kit.soybean`, is of this subcategory: every grain closes alike.
fn kit_of(subcategory: &str) -> Kit {
    let mut kit = Kit::new();
    kit.soybean.subcategory = Some(subcategory.to_string());
    kit.ports.products = Arc::new(
        FakeProductCatalog::default()
            .with(kit.company_id, kit.soybean.clone())
            .with(kit.company_id, kit.corn.clone()),
    );
    kit
}

fn bought(kit: &Kit, grams: i64, price: i64) {
    let mut purchase = Purchase::new(PurchaseDraft {
        company_id: kit.company_id,
        producer_id: kit.producer,
        product_id: kit.soybean.id,
        quantity: grams,
        purchased_on: date("2026-03-10"),
        purchased_at: None,
        harvest_id: Some(kit.harvest.id),
    })
    .unwrap();
    purchase
        .price_at_spot(SpotPrice::new(Uuid::now_v7(), price, 0).unwrap())
        .unwrap();
    kit.store.seed(|state| state.purchases.push(purchase));
}

fn refuse(kit: &Kit, code: &str, grams: i64, weighed_at: &str, harvest_id: Option<Uuid>) -> Uuid {
    let id = Uuid::now_v7();
    kit.tickets.refuse(
        kit.company_id,
        harvest_id,
        RefusedExit {
            id,
            scale_code: code.to_string(),
            product_id: kit.soybean.id,
            quantity_grams: grams,
            customer_id: Some(kit.buyer),
            second_weighing_at: moment(weighed_at),
            old_one_in_review: false,
        },
    );
    id
}

fn example() -> Example {
    example_of("corn")
}

fn example_of(subcategory: &str) -> Example {
    let kit = kit_of(subcategory);
    let c1 = kit.contract(
        ContractKind::Purchase,
        1_500,
        Pricing::ToBeFixed,
        PaymentModality::OnDelivery,
        None,
        None,
    );
    let v1 = kit.contract(
        ContractKind::Sale,
        3_500,
        Pricing::Fixed(12_100),
        PaymentModality::OnDelivery,
        None,
        None,
    );
    let mut fixed = Purchase::new(PurchaseDraft {
        company_id: kit.company_id,
        producer_id: kit.producer,
        product_id: kit.soybean.id,
        quantity: sacks(1_000),
        purchased_on: date("2026-03-10"),
        purchased_at: None,
        harvest_id: Some(kit.harvest.id),
    })
    .unwrap();
    fixed.price_by_contract(c1.id(), 11_400, None).unwrap();
    kit.store.seed(|state| state.purchases.push(fixed));
    bought(&kit, sacks(3_000), 11_600);
    let mut typed = kit.sale(kit.buyer, 1_500, "2026-03-11T12:00:00Z");
    typed.price_typed(11_900, None).unwrap();
    kit.store_sale(&typed);
    for (count, at) in [
        (1_500, "2026-03-12T12:00:00Z"),
        (1_000, "2026-04-20T12:00:00Z"),
    ] {
        let mut delivered = kit.sale(kit.buyer, count, at);
        delivered
            .price_by_fixed_contract(v1.id(), 12_100, None)
            .unwrap();
        kit.store_sale(&delivered);
    }
    let (magno, clovito, pedro) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    kit.partners.set(kit.company_id, magno, "Magno");
    kit.partners.set(kit.company_id, clovito, "Clovito");
    kit.partners.set(kit.company_id, pedro, "Pedro");
    for (owner, count) in [
        (magno, 18_430),
        (clovito, 13_275),
        (kit.producer, 800),
        (pedro, 1_200),
    ] {
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            Some(owner),
            Some(kit.harvest.id),
            sacks(count),
        );
    }
    let mut settings = Settings::defaults(kit.company_id);
    settings.set_shareholders(vec![magno, clovito]);
    kit.store.seed(|state| state.settings.push(settings));
    kit.board_price(kit.soybean.id, "2026-04-01T12:00:00Z", 12_000);
    let ticket_1201 = refuse(
        &kit,
        "1201",
        15_000_000,
        "2026-04-22T10:00:00Z",
        Some(kit.harvest.id),
    );
    let ticket_1202 = refuse(&kit, "1202", 5_799_000, "2026-04-23T10:00:00Z", None);
    let owner_id = Uuid::now_v7();
    kit.members.set(kit.company_id, owner_id, OWNER_NAME);
    let owner = Actor::user(
        Some(Uuid::now_v7()),
        owner_id,
        kit.company_id,
        true,
        BTreeSet::new(),
    );
    Example {
        kit,
        owner,
        ticket_1201,
        ticket_1202,
        magno,
        clovito,
        pedro,
    }
}

fn priced(kit: &Kit, price: i64) -> Vec<ClosingInput> {
    vec![ClosingInput {
        product_id: kit.soybean.id,
        beyond_stock: Some(TECHNICAL_SURPLUS.to_string()),
        beyond_stock_quantity: None,
        surplus_price_per_sack: Some(price),
        excluded_ticket_ids: Vec::new(),
    }]
}

fn waiting_entry(kit: &Kit) -> Vec<ClosingInput> {
    vec![ClosingInput {
        product_id: kit.soybean.id,
        beyond_stock: Some(MISSING_ENTRY.to_string()),
        ..ClosingInput::default()
    }]
}

async fn preview(kit: &Kit, actor: &Actor) -> Result<ClosingView, UseCaseError> {
    PreviewHarvestClosingUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            actor,
            PreviewHarvestClosingRequest {
                harvest_id: Some(kit.harvest.id),
            },
        )
        .await
        .map(|response| response.data)
}

/// The quantities the screen shows and sends back, for the products that name none.
async fn as_seen(kit: &Kit, actor: &Actor, mut products: Vec<ClosingInput>) -> Vec<ClosingInput> {
    let Ok(view) = preview(kit, actor).await else {
        return products;
    };
    for input in &mut products {
        let Some(product) = view
            .closing
            .products()
            .iter()
            .find(|product| product.product_id == input.product_id)
        else {
            continue;
        };
        let loads: i64 = view
            .closing
            .tickets()
            .iter()
            .filter(|ticket| {
                ticket.product_id == input.product_id
                    && !input.excluded_ticket_ids.contains(&ticket.ticket_id)
            })
            .map(|ticket| ticket.quantity)
            .sum();
        input
            .beyond_stock_quantity
            .get_or_insert((loads - product.figures.company_stock).max(0));
    }
    products
}

async fn close(
    kit: &Kit,
    actor: &Actor,
    products: Vec<ClosingInput>,
) -> Result<ClosingView, UseCaseError> {
    let products = as_seen(kit, actor, products).await;
    CloseHarvestUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            actor,
            CloseHarvestRequest {
                harvest_id: Some(kit.harvest.id),
                products,
            },
        )
        .await
        .map(|response| response.data)
}

async fn reopen(
    kit: &Kit,
    actor: &Actor,
    id: Uuid,
    reason: &str,
) -> Result<ClosingView, UseCaseError> {
    ReopenHarvestClosingUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            actor,
            ReopenHarvestClosingRequest {
                id,
                reason: reason.to_string(),
            },
        )
        .await
        .map(|response| response.data)
}

async fn answer(kit: &Kit, closing_id: Uuid, result: SurplusResult) -> bool {
    ApplyHarvestSurplusResultUseCase::new(kit.repositories.clone())
        .handle(
            &kit.system(),
            ApplyHarvestSurplusResultRequest {
                closing_id,
                result,
                inbox: inbox("finance.HarvestSurplusRecorded"),
            },
        )
        .await
        .unwrap()
        .applied
}

fn closed_events(kit: &Kit) -> Vec<HarvestClosed> {
    kit.store
        .events()
        .iter()
        .filter(|envelope| envelope.event_type == "HarvestClosed")
        .map(decode::<HarvestClosed>)
        .collect()
}

fn invalid_field(result: Result<ClosingView, UseCaseError>) -> &'static str {
    match result {
        Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
        other => panic!("expected invalid, got {:?}", other.map(|view| view.closing)),
    }
}

fn rule_of(result: Result<ClosingView, UseCaseError>) -> (&'static str, String) {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, message })) => (code, message),
        other => panic!("expected a rule, got {:?}", other.map(|view| view.closing)),
    }
}

#[tokio::test]
async fn the_preview_proposes_the_refused_loads_with_their_buyer_and_the_lousa() {
    let example = example();
    let kit = &example.kit;

    let view = preview(kit, &example.owner).await.unwrap();

    assert_eq!(view.harvest_name.as_deref(), Some("Soja 2025/26"));
    assert_eq!(view.harvest_starts_on, Some(date("2025-09-01")));
    assert_eq!(view.harvest_ends_on, Some(date("2026-04-30")));
    let tickets: Vec<_> = view
        .tickets
        .iter()
        .map(|ticket| {
            (
                ticket.ticket.ticket_id,
                ticket.scale_code.as_deref(),
                ticket.ticket.second_weighing_at,
                ticket.customer_name.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        tickets,
        [
            (
                example.ticket_1201,
                Some("1201"),
                moment("2026-04-22T10:00:00Z"),
                Some(PARTNER_NAMES[1])
            ),
            (
                example.ticket_1202,
                Some("1202"),
                moment("2026-04-23T10:00:00Z"),
                Some(PARTNER_NAMES[1])
            ),
        ]
    );
    let soybean = &view.products[0];
    assert_eq!(soybean.product.missing_quantity, Some(20_799_000));
    assert_eq!(
        soybean.product.surplus,
        Default::default(),
        "nothing is preselected"
    );
    assert_eq!(view.closing.total_result(), Some(1_900_000));
    assert_eq!(
        soybean
            .board_price
            .as_ref()
            .map(|lousa| lousa.price_per_sack()),
        Some(12_000)
    );
    assert_eq!(kit.store.commits(), 0);
    assert!(kit.store.events().is_empty());
}

#[tokio::test]
async fn the_closing_keeps_the_figures_of_the_harvest_and_its_sobra() {
    let example = example();
    let kit = &example.kit;

    let view = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();

    let closing = &view.closing;
    let soybean = &closing.products()[0];
    let figures = soybean.figures;
    assert_eq!(figures.bought, sacks(4_000));
    assert_eq!(figures.average_purchase_price, Some(11_550));
    assert_eq!(figures.sold, sacks(4_000));
    assert_eq!(figures.average_sale_price, Some(12_025));
    assert_eq!(figures.gain_per_sack, Some(475));
    assert_eq!(figures.gross_result, Some(1_900_000));
    assert_eq!(figures.to_deliver, sacks(1_000));
    assert_eq!(figures.to_receive, sacks(500));
    assert_eq!(figures.company_stock, 0);
    assert_eq!(figures.uncovered, sacks(500));
    assert_eq!(soybean.surplus.quantity, 20_799_000);
    assert_eq!(soybean.surplus.price_per_sack, Some(12_000));
    assert_eq!(soybean.surplus.value, 4_159_800);
    assert_eq!(soybean.surplus.status, Some(SurplusStatus::Requested));
    assert_eq!(closing.total_result(), Some(6_059_800));
    assert_eq!(closing.status(), ClosingStatus::Closed);
    assert!(!closing.partial());
    assert_eq!(view.closed_by_name.as_deref(), Some(OWNER_NAME));
    let owners: Vec<_> = view
        .owners
        .as_ref()
        .unwrap()
        .iter()
        .map(|owner| {
            (
                owner.owner.owner_id,
                owner.owner.group,
                owner.owner.quantity,
            )
        })
        .collect();
    assert_eq!(
        owners,
        [
            (Some(example.clovito), OwnerGroup::House, sacks(13_275)),
            (Some(example.magno), OwnerGroup::House, sacks(18_430)),
            (Some(kit.producer), OwnerGroup::ThirdParty, sacks(800)),
            (Some(example.pedro), OwnerGroup::ThirdParty, sacks(1_200)),
        ]
    );
    let silo: i64 = owners.iter().map(|(_, _, quantity)| quantity).sum();
    assert_eq!(silo, sacks(33_705));
    assert_eq!(kit.store.state().harvest_closings.len(), 1);
}

#[tokio::test]
async fn the_closing_keeps_a_negative_producer_balance_as_history() {
    let example = example();
    let kit = &example.kit;
    kit.stock.set(
        kit.company_id,
        kit.soybean.id,
        Some(example.pedro),
        Some(kit.harvest.id),
        -sacks(300),
    );

    let view = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();

    let owners = view.owners.as_ref().unwrap();
    let pedro = owners
        .iter()
        .find(|owner| owner.owner.owner_id == Some(example.pedro))
        .unwrap();
    assert_eq!(pedro.owner.quantity, -sacks(300));
    assert_eq!(pedro.owner.group, OwnerGroup::ThirdParty);
    let silo: i64 = owners.iter().map(|owner| owner.owner.quantity).sum();
    assert_eq!(silo, sacks(33_705 - 1_200 - 300));
    assert_eq!(
        view.closing.products()[0].surplus.quantity,
        20_799_000,
        "a negative producer balance is not part of the sobra"
    );
    assert_eq!(kit.store.state().harvest_closings.len(), 1);
}

#[tokio::test]
async fn the_closing_asks_the_stock_for_the_sobra_with_its_tickets() {
    let example = example();
    let kit = &example.kit;

    let view = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();

    let events = closed_events(kit);
    assert_eq!(events.len(), 1);
    let event = &events[0];
    assert_eq!(event.closing_id, view.closing.id());
    assert_eq!(event.harvest_id, kit.harvest.id);
    assert_eq!(event.occurred_at, view.closing.closed_at());
    assert_eq!(event.surplus.len(), 1);
    assert_eq!(event.surplus[0].product_id, kit.soybean.id);
    assert_eq!(event.surplus[0].quantity, 20_799_000);
    assert_eq!(
        event.surplus[0].ticket_ids,
        [example.ticket_1201, example.ticket_1202]
    );
}

#[tokio::test]
async fn the_sheet_of_the_user_comes_out_to_the_cent() {
    let kit = kit_of("corn");
    bought(&kit, 349_224_000, 11_310);
    let mut sold = kit.sale(kit.buyer, 6_100, "2026-03-11T12:00:00Z");
    sold.price_typed(11_780, None).unwrap();
    kit.store_sale(&sold);
    refuse(&kit, "1201", 20_799_000, "2026-04-22T10:00:00Z", None);

    let view = close(&kit, &kit.owner(), priced(&kit, 12_000))
        .await
        .unwrap();

    let product = &view.closing.products()[0];
    assert_eq!(product.figures.bought, 349_224_000);
    assert_eq!(product.figures.average_purchase_price, Some(11_310));
    assert_eq!(product.figures.average_sale_price, Some(11_780));
    assert_eq!(product.figures.gain_per_sack, Some(470));
    assert_eq!(product.figures.gross_result, Some(2_735_588));
    assert_eq!(product.surplus.value, 4_159_800);
}

#[tokio::test]
async fn the_company_balance_left_in_the_harvest_comes_off_the_sobra() {
    let example = example();
    let kit = &example.kit;
    kit.stock.set(
        kit.company_id,
        kit.soybean.id,
        None,
        Some(kit.harvest.id),
        6_000_000,
    );

    let view = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();

    assert_eq!(view.closing.products()[0].surplus.quantity, 14_799_000);
    assert_eq!(closed_events(kit)[0].surplus[0].quantity, 14_799_000);
}

#[tokio::test]
async fn a_left_out_ticket_stays_out_of_the_sobra_and_of_the_stock() {
    let example = example();
    let kit = &example.kit;

    let view = close(
        kit,
        &example.owner,
        vec![ClosingInput {
            excluded_ticket_ids: vec![example.ticket_1202],
            ..priced(kit, 12_000).remove(0)
        }],
    )
    .await
    .unwrap();

    assert_eq!(view.closing.products()[0].surplus.quantity, 15_000_000);
    assert_eq!(
        loads(&view),
        [
            (example.ticket_1201, None),
            (example.ticket_1202, Some(RefusedLoad::LeftOut)),
        ]
    );
    assert_eq!(
        closed_events(kit)[0].surplus[0].ticket_ids,
        [example.ticket_1201]
    );
}

#[tokio::test]
async fn only_loads_of_the_harvest_weighed_since_its_start_are_proposed() {
    let example = example();
    let kit = &example.kit;
    refuse(kit, "0900", 1_000_000, "2025-08-31T12:00:00Z", None);
    refuse(
        kit,
        "1300",
        1_000_000,
        "2026-04-24T12:00:00Z",
        Some(kit.old_harvest.id),
    );

    let view = preview(kit, &example.owner).await.unwrap();

    let codes: Vec<_> = view
        .tickets
        .iter()
        .map(|ticket| ticket.scale_code.clone().unwrap())
        .collect();
    assert_eq!(codes, ["1201", "1202"]);
}

#[tokio::test]
async fn without_refused_loads_the_closing_has_no_sobra_and_asks_nothing_of_the_stock() {
    let example = example();
    let kit = &example.kit;
    kit.tickets.clear_refused();

    let view = close(kit, &example.owner, Vec::new()).await.unwrap();

    let product = &view.closing.products()[0];
    assert_eq!(product.surplus.quantity, 0);
    assert_eq!(product.surplus.status, None);
    assert_eq!(product.surplus.price_per_sack, None);
    assert!(view.closing.tickets().is_empty());
    assert!(closed_events(kit).is_empty());
    assert_eq!(kit.store.state().harvest_closings.len(), 1);
}

#[tokio::test]
async fn loads_within_the_company_balance_are_reposted_without_a_sobra() {
    let example = example();
    let kit = &example.kit;
    kit.stock.set(
        kit.company_id,
        kit.soybean.id,
        None,
        Some(kit.harvest.id),
        sacks(1_000),
    );

    let view = close(kit, &example.owner, Vec::new()).await.unwrap();

    assert_eq!(view.closing.products()[0].surplus.status, None);
    let event = &closed_events(kit)[0];
    assert_eq!(event.surplus[0].quantity, 0);
    assert_eq!(event.surplus[0].ticket_ids.len(), 2);
}

#[tokio::test]
async fn the_stock_answer_records_or_refuses_the_sobra() {
    let example = example();
    let kit = &example.kit;
    let closed = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();
    let movement_id = Uuid::now_v7();

    assert!(
        answer(
            kit,
            closed.closing.id(),
            SurplusResult::Recorded(vec![(kit.soybean.id, movement_id)])
        )
        .await
    );

    let stored = kit.store.state().harvest_closings[0].clone();
    assert_eq!(
        stored.products()[0].surplus.status,
        Some(SurplusStatus::Recorded)
    );
    assert_eq!(stored.products()[0].surplus.movement_id, Some(movement_id));
    assert!(
        !answer(
            kit,
            closed.closing.id(),
            SurplusResult::Rejected("invalid".to_string())
        )
        .await
    );
    assert_eq!(
        kit.store.state().harvest_closings[0].products()[0]
            .surplus
            .status,
        Some(SurplusStatus::Recorded)
    );
}

#[tokio::test]
async fn a_sobra_the_stock_refuses_stays_in_the_closing_with_its_cause() {
    let example = example();
    let kit = &example.kit;
    let closed = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();

    assert!(
        answer(
            kit,
            closed.closing.id(),
            SurplusResult::Rejected("harvest_not_found".to_string())
        )
        .await
    );

    let stored = &kit.store.state().harvest_closings[0];
    let surplus = &stored.products()[0].surplus;
    assert_eq!(surplus.status, Some(SurplusStatus::Rejected));
    assert_eq!(surplus.rejection_code.as_deref(), Some("harvest_not_found"));
    assert_eq!(stored.status(), ClosingStatus::Closed);
}

#[tokio::test]
async fn only_the_system_answers_for_the_stock_and_once_per_event() {
    let example = example();
    let kit = &example.kit;
    let closed = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();
    let usecase = ApplyHarvestSurplusResultUseCase::new(kit.repositories.clone());
    let entry = inbox("finance.HarvestSurplusRejected");

    assert!(matches!(
        usecase
            .handle(
                &example.owner,
                ApplyHarvestSurplusResultRequest {
                    closing_id: closed.closing.id(),
                    result: SurplusResult::Rejected("invalid".to_string()),
                    inbox: entry,
                },
            )
            .await,
        Err(UseCaseError::Forbidden("system"))
    ));
    let commits = kit.store.commits();
    usecase
        .handle(
            &kit.system(),
            ApplyHarvestSurplusResultRequest {
                closing_id: Uuid::now_v7(),
                result: SurplusResult::Rejected("invalid".to_string()),
                inbox: entry,
            },
        )
        .await
        .unwrap();
    usecase
        .handle(
            &kit.system(),
            ApplyHarvestSurplusResultRequest {
                closing_id: closed.closing.id(),
                result: SurplusResult::Rejected("invalid".to_string()),
                inbox: entry,
            },
        )
        .await
        .unwrap();
    assert_eq!(kit.store.commits(), commits + 1);
    assert_eq!(
        kit.store.state().harvest_closings[0].products()[0]
            .surplus
            .status,
        Some(SurplusStatus::Requested)
    );
}

#[tokio::test]
async fn what_moves_after_the_closing_never_changes_it_and_the_position_shows_it() {
    let example = example();
    let kit = &example.kit;
    let closed = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();
    let mut late = kit.sale(kit.buyer, 500, "2026-05-02T12:00:00Z");
    late.price_typed(12_200, None).unwrap();
    kit.store_sale(&late);

    let kept = GetHarvestClosingUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &example.owner,
            GetHarvestClosingRequest {
                id: closed.closing.id(),
            },
        )
        .await
        .unwrap()
        .data;
    let position = HarvestPositionUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &example.owner,
            HarvestPositionRequest {
                harvest_id: Some(kit.harvest.id),
            },
        )
        .await
        .unwrap();

    assert_eq!(kept.closing, closed.closing);
    assert_eq!(kept.closing.products()[0].figures.sold, sacks(4_000));
    assert_eq!(position.products[0].position.sold.quantity(), sacks(4_500));
    assert_eq!(
        position.closing.map(|closing| closing.id()),
        Some(closed.closing.id())
    );
}

#[tokio::test]
async fn what_moves_in_the_stock_after_the_closing_marks_it_outdated_until_it_is_reopened() {
    let example = example();
    let kit = &example.kit;
    kit.stock.record(
        kit.company_id,
        kit.harvest.id,
        moment("2026-03-01T12:00:00Z"),
        None,
    );
    let closed = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap()
        .closing;
    let get = async || {
        GetHarvestClosingUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&example.owner, GetHarvestClosingRequest { id: closed.id() })
            .await
            .unwrap()
            .data
    };
    let listed = async || {
        ListHarvestClosingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &example.owner,
                ListHarvestClosingsRequest {
                    harvest_id: None,
                    status: None,
                    page: None,
                    per_page: None,
                },
            )
            .await
            .unwrap()
            .data
    };
    let later = closed.closed_at() + chrono::Duration::minutes(5);
    let own = Some(example.ticket_1201);
    kit.stock.record(kit.company_id, kit.harvest.id, later, own);
    kit.stock
        .record(kit.company_id, kit.old_harvest.id, later, None);
    assert!(!get().await.outdated);
    assert!(!listed().await[0].outdated);

    kit.stock
        .record(kit.company_id, kit.harvest.id, later, Some(Uuid::now_v7()));

    assert!(get().await.outdated);
    assert_eq!(get().await.closing, closed);
    assert!(listed().await[0].outdated);
    answer(
        kit,
        closed.id(),
        SurplusResult::Rejected("invalid".to_string()),
    )
    .await;
    reopen(
        kit,
        &example.owner,
        closed.id(),
        "Entrada registrada depois",
    )
    .await
    .unwrap();
    assert!(!get().await.outdated);
    assert!(!listed().await[0].outdated);
}

#[tokio::test]
async fn a_closed_harvest_refuses_another_closing_and_its_preview() {
    let example = example();
    let kit = &example.kit;
    let closed = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();
    let expected = format!(
        "A safra Soja 2025/26 já foi fechada em {}. Reabra o fechamento para fechar de novo.",
        format_date(date_of(closed.closing.closed_at()))
    );

    for result in [
        preview(kit, &example.owner).await,
        close(kit, &example.owner, priced(kit, 12_000)).await,
    ] {
        let (code, message) = rule_of(result);
        assert_eq!(code, "harvest_already_closed");
        assert_eq!(message, expected);
    }
    assert_eq!(kit.store.state().harvest_closings.len(), 1);
}

#[tokio::test]
async fn sacks_sold_without_a_price_make_the_closing_partial() {
    let example = example();
    let kit = &example.kit;
    let to_fix = kit.contract(
        ContractKind::Sale,
        300,
        Pricing::ToBeFixed,
        PaymentModality::OnDelivery,
        None,
        None,
    );
    let mut waiting = kit.sale(kit.buyer, 300, "2026-04-25T12:00:00Z");
    waiting.allocate_to_be_fixed(to_fix.id(), None).unwrap();
    kit.store_sale(&waiting);

    let view = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();

    assert!(view.closing.partial());
    assert_eq!(view.closing.products()[0].figures.sold_unpriced, sacks(300));
}

#[tokio::test]
async fn a_sobra_needs_its_price_and_left_out_ids_must_be_proposed() {
    let example = example();
    let kit = &example.kit;

    for price in [None, Some(0), Some(-1)] {
        let mut products = priced(kit, 0);
        products[0].surplus_price_per_sack = price;
        match close(kit, &example.owner, products).await {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "products.0.surplus_price_per_sack");
                assert_eq!(
                    message,
                    "Informe o preço por saca da sobra, maior que zero."
                );
            }
            other => panic!("expected invalid, got {:?}", other.map(|view| view.closing)),
        }
    }
    assert_eq!(
        invalid_field(close(kit, &example.owner, Vec::new()).await),
        "products"
    );
    assert_eq!(
        invalid_field(
            close(
                kit,
                &example.owner,
                vec![
                    ClosingInput {
                        product_id: kit.corn.id,
                        ..ClosingInput::default()
                    },
                    ClosingInput {
                        excluded_ticket_ids: vec![Uuid::now_v7()],
                        ..priced(kit, 12_000).remove(0)
                    },
                ],
            )
            .await
        ),
        "products.1.excluded_ticket_ids"
    );
    assert!(kit.store.state().harvest_closings.is_empty());
    assert!(kit.store.events().is_empty());
}

#[tokio::test]
async fn a_repeated_product_and_too_many_products_are_invalid_with_their_index() {
    let example = example();
    let kit = &example.kit;
    let other = |_| ClosingInput {
        product_id: Uuid::now_v7(),
        ..ClosingInput::default()
    };
    let mut repeated: Vec<ClosingInput> = (0..11).map(other).collect();
    repeated.extend(priced(kit, 12_000));
    repeated.extend(priced(kit, 12_000));
    let mut beyond_ten: Vec<ClosingInput> = (0..11).map(other).collect();
    beyond_ten.push(ClosingInput {
        excluded_ticket_ids: vec![Uuid::now_v7()],
        ..priced(kit, 12_000).remove(0)
    });

    assert_eq!(
        invalid_field(close(kit, &example.owner, repeated).await),
        "products.12.product_id"
    );
    assert_eq!(
        invalid_field(close(kit, &example.owner, beyond_ten).await),
        "products.11.excluded_ticket_ids"
    );
    assert_eq!(
        invalid_field(close(kit, &example.owner, (0..101).map(other).collect()).await),
        "products"
    );
    assert!(kit.store.state().harvest_closings.is_empty());
}

#[tokio::test]
async fn the_close_permission_previews_and_closes_but_reading_needs_the_report() {
    let example = example();
    let kit = &example.kit;
    let closer = kit.member(&["harvest_closing:create"]);
    let reader = kit.member(&["finance_report:read"]);

    for denied in [
        preview(kit, &reader).await.err(),
        close(kit, &reader, priced(kit, 12_000)).await.err(),
    ] {
        assert!(matches!(
            denied,
            Some(UseCaseError::Forbidden("harvest_closing:create"))
        ));
    }
    let previewed = preview(kit, &closer).await.unwrap();
    assert_eq!(previewed.owners, None);
    match close(kit, &closer, priced(kit, 12_000)).await {
        Err(UseCaseError::ForbiddenBecause {
            permission,
            message,
        }) => {
            assert_eq!(permission, "owner");
            assert_eq!(
                message,
                "Só o dono pode escolher “Sobra técnica”: ela entra no resultado da safra sem entrada de dinheiro nem de grão."
            );
        }
        other => panic!(
            "expected forbidden, got {:?}",
            other.map(|view| view.closing)
        ),
    }
    assert!(kit.store.state().harvest_closings.is_empty());
    let closed = close(kit, &closer, waiting_entry(kit)).await.unwrap();
    assert_eq!(closed.owners, None);
    assert_eq!(closed.closing.owners().len(), 4);
    let get = GetHarvestClosingUseCase::new(kit.repositories.clone(), kit.ports.clone());
    assert!(matches!(
        get.handle(
            &closer,
            GetHarvestClosingRequest {
                id: closed.closing.id()
            }
        )
        .await,
        Err(UseCaseError::Forbidden("finance_report:read"))
    ));
    let read = get
        .handle(
            &reader,
            GetHarvestClosingRequest {
                id: closed.closing.id(),
            },
        )
        .await
        .unwrap();
    assert_eq!(read.data.owners, None);
    let with_balances = get
        .handle(
            &kit.member(&["finance_report:read", "stock_balance:read"]),
            GetHarvestClosingRequest {
                id: closed.closing.id(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        with_balances.data.owners.map(|owners| owners.len()),
        Some(4)
    );
}

#[tokio::test]
async fn a_harvest_or_closing_of_another_company_is_not_found() {
    let example = example();
    let kit = &example.kit;
    let other = Kit::new();
    let closed = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();

    let stranger_harvest =
        PreviewHarvestClosingUseCase::new(other.repositories.clone(), other.ports.clone())
            .handle(
                &other.owner(),
                PreviewHarvestClosingRequest {
                    harvest_id: Some(kit.harvest.id),
                },
            )
            .await;
    let stranger_closing =
        GetHarvestClosingUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &crate::application::usecases::fixtures::owner(Uuid::now_v7()),
                GetHarvestClosingRequest {
                    id: closed.closing.id(),
                },
            )
            .await;

    assert!(matches!(
        stranger_harvest,
        Err(UseCaseError::NotFound("harvest"))
    ));
    assert!(matches!(
        stranger_closing,
        Err(UseCaseError::NotFound("harvest_closing"))
    ));
}

#[tokio::test]
async fn the_audit_keeps_what_the_closing_keeps_with_its_partners_as_subjects() {
    let example = example();
    let kit = &example.kit;

    let view = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();

    let actions = kit.store.actions();
    let action = actions
        .iter()
        .find(|action| action.action == "finance.harvest_closing.close")
        .unwrap();
    assert_eq!(action.entity_id, view.closing.id());
    let after = action.after.as_ref().unwrap();
    assert_eq!(after["products"][0]["surplus_quantity"], 20_799_000);
    assert_eq!(after["owners"].as_array().unwrap().len(), 4);
    assert_eq!(after["tickets"].as_array().unwrap().len(), 2);
    let mut subjects = action.subject_ids.clone();
    subjects.sort();
    let mut expected = vec![
        example.magno,
        example.clovito,
        example.pedro,
        kit.producer,
        kit.buyer,
    ];
    expected.sort();
    assert_eq!(subjects, expected);
}

#[tokio::test]
async fn the_owner_reopens_a_closing_which_stays_as_history() {
    let example = example();
    let kit = &example.kit;
    let closed = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();
    answer(
        kit,
        closed.closing.id(),
        SurplusResult::Recorded(vec![(kit.soybean.id, Uuid::now_v7())]),
    )
    .await;

    assert!(matches!(
        reopen(
            kit,
            &kit.member(crate::PERMISSIONS),
            closed.closing.id(),
            "Motivo"
        )
        .await,
        Err(UseCaseError::Forbidden("owner"))
    ));
    assert_eq!(
        invalid_field(reopen(kit, &example.owner, closed.closing.id(), "Errou ali").await),
        "reason"
    );
    let reopened = reopen(
        kit,
        &example.owner,
        closed.closing.id(),
        "Compra de 200 sc registrada depois do fechamento",
    )
    .await
    .unwrap();

    assert_eq!(reopened.closing.status(), ClosingStatus::Reopened);
    assert_eq!(reopened.reopened_by_name.as_deref(), Some(OWNER_NAME));
    assert_eq!(
        reopened.closing.reopen_reason(),
        Some("Compra de 200 sc registrada depois do fechamento")
    );
    let action = kit
        .store
        .actions()
        .into_iter()
        .find(|action| action.action == "finance.harvest_closing.reopen")
        .unwrap();
    assert_eq!(action.personal_fields, ["/reopen_reason"]);
    assert_eq!(closed_events(kit).len(), 1);
    let position = HarvestPositionUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &example.owner,
            HarvestPositionRequest {
                harvest_id: Some(kit.harvest.id),
            },
        )
        .await
        .unwrap();
    assert!(position.closing.is_none());
}

#[tokio::test]
async fn a_new_closing_carries_the_recorded_sobra_and_proposes_only_loads_refused_since() {
    let example = example();
    let kit = &example.kit;
    let first = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();
    answer(
        kit,
        first.closing.id(),
        SurplusResult::Recorded(vec![(kit.soybean.id, Uuid::now_v7())]),
    )
    .await;
    reopen(
        kit,
        &example.owner,
        first.closing.id(),
        "Compra de 200 sc registrada depois do fechamento",
    )
    .await
    .unwrap();
    bought(kit, sacks(200), 11_600);
    let late = refuse(kit, "1250", 600_000, "2026-05-10T10:00:00Z", None);

    let second = close(kit, &example.owner, priced(kit, 12_100))
        .await
        .unwrap();

    let product = &second.closing.products()[0];
    assert_eq!(product.figures.bought, sacks(4_200));
    assert_eq!(product.carried_surplus_quantity, 20_799_000);
    assert_eq!(product.carried_surplus_value, 4_159_800);
    assert_eq!(product.surplus.quantity, 600_000);
    assert_eq!(product.surplus.value, 121_000);
    let ticket_ids: Vec<Uuid> = second
        .tickets
        .iter()
        .map(|ticket| ticket.ticket.ticket_id)
        .collect();
    assert_eq!(ticket_ids, [late]);
    assert_eq!(
        second.closing.total_result(),
        product
            .figures
            .gross_result
            .map(|result| result + 4_159_800 + 121_000)
    );

    let list = ListHarvestClosingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &example.owner,
            ListHarvestClosingsRequest {
                harvest_id: Some(kit.harvest.id),
                status: None,
                page: None,
                per_page: None,
            },
        )
        .await
        .unwrap();
    let listed: Vec<_> = list
        .data
        .iter()
        .map(|view| (view.closing.id(), view.closing.status()))
        .collect();
    assert_eq!(
        listed,
        [
            (second.closing.id(), ClosingStatus::Closed),
            (first.closing.id(), ClosingStatus::Reopened),
        ]
    );
    assert_eq!(list.meta.total, 2);
}

#[tokio::test]
async fn a_reopened_closing_cannot_reopen_and_a_waiting_sobra_blocks_it() {
    let example = example();
    let kit = &example.kit;
    let closed = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();

    let (code, message) = rule_of(
        reopen(
            kit,
            &example.owner,
            closed.closing.id(),
            "Motivo da reabertura",
        )
        .await,
    );
    assert_eq!(code, "harvest_closing_surplus_pending");
    assert_eq!(
        message,
        "O estoque ainda está lançando a sobra deste fechamento. Tente de novo em instantes."
    );
    answer(
        kit,
        closed.closing.id(),
        SurplusResult::Rejected("product_not_found".to_string()),
    )
    .await;
    let reopened = reopen(
        kit,
        &example.owner,
        closed.closing.id(),
        "Motivo da reabertura",
    )
    .await
    .unwrap();
    let (code, message) = rule_of(
        reopen(
            kit,
            &example.owner,
            closed.closing.id(),
            "Motivo da reabertura",
        )
        .await,
    );
    assert_eq!(code, "harvest_closing_reopened");
    assert_eq!(
        message,
        format!(
            "Este fechamento já foi reaberto em {}.",
            format_date(date_of(reopened.closing.reopened_at().unwrap()))
        )
    );
}

#[tokio::test]
async fn the_tickets_of_a_refused_sobra_are_proposed_again() {
    let example = example();
    let kit = &example.kit;
    let closed = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();
    answer(
        kit,
        closed.closing.id(),
        SurplusResult::Rejected("product_not_found".to_string()),
    )
    .await;
    reopen(kit, &example.owner, closed.closing.id(), "Produto refeito")
        .await
        .unwrap();

    let view = preview(kit, &example.owner).await.unwrap();

    let ticket_ids: Vec<Uuid> = view
        .tickets
        .iter()
        .map(|ticket| ticket.ticket.ticket_id)
        .collect();
    assert_eq!(ticket_ids, [example.ticket_1201, example.ticket_1202]);
    assert_eq!(view.products[0].product.carried_surplus_quantity, 0);
}

#[tokio::test]
async fn without_a_lousa_the_preview_has_no_price_to_suggest() {
    let kit = kit_of("corn");
    bought(&kit, sacks(10), 11_600);
    refuse(
        &kit,
        "1301",
        6_000_000,
        "2026-04-22T10:00:00Z",
        Some(kit.harvest.id),
    );
    let owner_id = Uuid::now_v7();
    kit.members.set(kit.company_id, owner_id, OWNER_NAME);
    let owner = Actor::user(None, owner_id, kit.company_id, true, BTreeSet::new());

    let view = preview(&kit, &owner).await.unwrap();

    let product = &view.products[0];
    assert_eq!(product.board_price, None);
    assert_eq!(product.product.missing_quantity, Some(6_000_000));
    assert_eq!(product.product.surplus, Default::default());
    assert!(kit.store.events().is_empty());
}

#[tokio::test]
async fn without_a_sobra_the_preview_has_its_total_with_or_without_a_lousa() {
    let example = example();
    let kit = &example.kit;
    kit.tickets.clear_refused();

    let with_lousa = preview(kit, &example.owner).await.unwrap();
    kit.store.seed(|state| state.board_prices.clear());
    let without_lousa = preview(kit, &example.owner).await.unwrap();

    for view in [with_lousa, without_lousa] {
        assert_eq!(view.products[0].product.surplus.known_value(), Some(0));
        assert_eq!(view.closing.total_result(), Some(1_900_000));
    }
}

#[tokio::test]
async fn the_preview_shows_what_went_beyond_the_stock_of_each_product_apart() {
    let example = example();
    let kit = &example.kit;
    kit.stock.set(
        kit.company_id,
        kit.corn.id,
        Some(kit.producer),
        Some(kit.harvest.id),
        sacks(10),
    );
    kit.tickets.refuse(
        kit.company_id,
        Some(kit.harvest.id),
        RefusedExit {
            id: Uuid::now_v7(),
            scale_code: "1401".to_string(),
            product_id: kit.corn.id,
            quantity_grams: 6_000_000,
            customer_id: Some(kit.buyer),
            second_weighing_at: moment("2026-04-22T10:00:00Z"),
            old_one_in_review: false,
        },
    );

    let view = preview(kit, &example.owner).await.unwrap();

    let line_of = |product_id: Uuid| {
        view.products
            .iter()
            .find(|line| line.product.product_id == product_id)
            .unwrap()
    };
    let (soybean, corn) = (line_of(kit.soybean.id), line_of(kit.corn.id));
    assert_eq!(soybean.product.missing_quantity, Some(20_799_000));
    assert!(soybean.board_price.is_some());
    assert_eq!(corn.product.missing_quantity, Some(6_000_000));
    assert_eq!(corn.board_price, None);
}

#[tokio::test]
async fn without_a_lousa_a_typed_price_closes_and_values_the_sobra() {
    let example = example();
    let kit = &example.kit;
    kit.store.seed(|state| state.board_prices.clear());

    let view = close(kit, &example.owner, priced(kit, 11_800))
        .await
        .unwrap();

    let surplus = &view.closing.products()[0].surplus;
    assert_eq!(surplus.known_value(), Some(4_090_470));
    assert_eq!(view.closing.total_result(), Some(5_990_470));
}

#[tokio::test]
async fn the_stock_answer_for_a_closing_of_another_company_changes_nothing() {
    let example = example();
    let kit = &example.kit;
    let closed = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();

    let applied = ApplyHarvestSurplusResultUseCase::new(kit.repositories.clone())
        .handle(
            &Actor::system(None, Uuid::now_v7()),
            ApplyHarvestSurplusResultRequest {
                closing_id: closed.closing.id(),
                result: SurplusResult::Recorded(vec![(kit.soybean.id, Uuid::now_v7())]),
                inbox: inbox("finance.HarvestSurplusRecorded"),
            },
        )
        .await
        .unwrap()
        .applied;

    assert!(!applied);
    let stored = &kit.store.state().harvest_closings[0];
    assert_eq!(
        stored.products()[0].surplus.status,
        Some(SurplusStatus::Requested)
    );
    assert_eq!(stored.products()[0].surplus.movement_id, None);
}

#[tokio::test]
async fn a_closing_of_another_company_cannot_be_reopened() {
    let example = example();
    let kit = &example.kit;
    let closed = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();
    answer(
        kit,
        closed.closing.id(),
        SurplusResult::Recorded(vec![(kit.soybean.id, Uuid::now_v7())]),
    )
    .await;
    let stranger = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), true, BTreeSet::new());

    let result = reopen(kit, &stranger, closed.closing.id(), "Motivo da reabertura").await;

    assert!(matches!(
        result,
        Err(UseCaseError::NotFound("harvest_closing"))
    ));
    assert_eq!(
        kit.store.state().harvest_closings[0].status(),
        ClosingStatus::Closed
    );
}

#[tokio::test]
async fn the_audit_of_the_stock_answer_marks_the_reopen_reason_as_personal() {
    let example = example();
    let kit = &example.kit;
    let closed = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();

    assert!(
        answer(
            kit,
            closed.closing.id(),
            SurplusResult::Recorded(vec![(kit.soybean.id, Uuid::now_v7())]),
        )
        .await
    );

    let action = kit
        .store
        .actions()
        .into_iter()
        .find(|action| action.action == "finance.harvest_closing.apply_surplus_result")
        .unwrap();
    assert_eq!(action.personal_fields, ["/reopen_reason"]);
}

#[tokio::test]
async fn a_harvest_with_a_ticket_of_a_closed_month_is_not_closed_at_all() {
    let example = example();
    let kit = &example.kit;
    kit.store.close_month(kit.company_id, date("2026-04-01"));
    let commits = kit.store.commits();

    let refused = close(kit, &example.owner, priced(kit, 12_000)).await;

    assert!(matches!(
        refused,
        Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-04-01")
    ));
    assert_eq!(kit.store.commits(), commits);
    assert!(closed_events(kit).is_empty());
    let without_tickets = vec![ClosingInput {
        product_id: kit.soybean.id,
        excluded_ticket_ids: vec![example.ticket_1201, example.ticket_1202],
        ..ClosingInput::default()
    }];
    let closed = close(kit, &example.owner, without_tickets).await.unwrap();
    assert_eq!(
        loads(&closed),
        [
            (example.ticket_1201, Some(RefusedLoad::LeftOut)),
            (example.ticket_1202, Some(RefusedLoad::LeftOut)),
        ]
    );
}

#[tokio::test]
async fn one_ticket_of_a_closed_month_among_the_others_keeps_the_harvest_open() {
    let example = example();
    let kit = &example.kit;
    refuse(kit, "1100", 1_000_000, "2026-03-31T23:00:00Z", None);
    kit.store.close_month(kit.company_id, date("2026-03-01"));

    let refused = close(kit, &example.owner, priced(kit, 12_000)).await;

    assert!(matches!(
        refused,
        Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-03-01")
    ));
    assert!(closed_events(kit).is_empty());
}

#[tokio::test]
async fn a_ticket_held_by_the_review_of_the_old_one_is_counted_and_never_taken() {
    let example = example();
    let kit = &example.kit;
    let held = Uuid::now_v7();
    kit.tickets.refuse(
        kit.company_id,
        None,
        RefusedExit {
            id: held,
            scale_code: "1301".to_string(),
            product_id: kit.soybean.id,
            quantity_grams: 9_000_000,
            customer_id: Some(kit.buyer),
            second_weighing_at: moment("2026-04-22T10:00:00Z"),
            old_one_in_review: true,
        },
    );

    let preview = PreviewHarvestClosingUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &example.owner,
            PreviewHarvestClosingRequest {
                harvest_id: Some(kit.harvest.id),
            },
        )
        .await
        .unwrap();
    let closed = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();

    let ids = |tickets: &[ClosingTicketView]| -> Vec<Uuid> {
        tickets.iter().map(|line| line.ticket.ticket_id).collect()
    };
    let taken = [example.ticket_1201, example.ticket_1202];
    assert_eq!(preview.tickets_in_review, 1);
    assert_eq!(ids(&preview.data.tickets), taken);
    assert_eq!(ids(&closed.tickets), taken);
}

#[tokio::test]
async fn the_preview_counts_the_harvests_tickets_awaiting_approval_and_the_closing_goes_on() {
    let example = example();
    let kit = &example.kit;
    let waiting = async || {
        PreviewHarvestClosingUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &example.owner,
                PreviewHarvestClosingRequest {
                    harvest_id: Some(kit.harvest.id),
                },
            )
            .await
            .unwrap()
            .tickets_awaiting_approval
    };
    kit.tickets.await_approval(kit.company_id, Uuid::now_v7());
    kit.tickets.await_approval(Uuid::now_v7(), kit.harvest.id);
    assert_eq!(waiting().await, 0);

    for _ in 0..2 {
        kit.tickets.await_approval(kit.company_id, kit.harvest.id);
    }
    assert_eq!(waiting().await, 2);

    close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();
}

/// The harvest goes from 01/09/2025 to 30/04/2026, in Brasília: a ticket weighed after it is of
/// another harvest, however late the closing is.
#[tokio::test]
async fn the_preview_counts_a_waiting_ticket_without_a_harvest_only_from_its_first_to_its_last_day()
{
    let example = example();
    let kit = &example.kit;
    for weighed_at in [
        "2025-09-01T02:59:00Z",
        "2025-09-01T03:00:00Z",
        "2026-05-01T02:30:00Z",
        "2026-05-01T03:00:00Z",
    ] {
        kit.tickets.await_approval_without_harvest(
            kit.company_id,
            kit.soybean.id,
            moment(weighed_at),
        );
    }

    let preview = PreviewHarvestClosingUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &example.owner,
            PreviewHarvestClosingRequest {
                harvest_id: Some(kit.harvest.id),
            },
        )
        .await
        .unwrap();

    assert_eq!(preview.tickets_awaiting_approval, 2);
}

/// Where the grain outside the harvest is, how much, and `earlier`.
type OutsideLine = (Option<String>, i64, bool);

/// The soybean's lines of the grain outside the harvest.
async fn outside(kit: &Kit, actor: &Actor) -> Option<Vec<OutsideLine>> {
    PreviewHarvestClosingUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            actor,
            PreviewHarvestClosingRequest {
                harvest_id: Some(kit.harvest.id),
            },
        )
        .await
        .unwrap()
        .outside_stock
        .map(|outside| {
            outside
                .get(&kit.soybean.id)
                .into_iter()
                .flatten()
                .map(|stock| {
                    let name = stock.harvest.as_ref().map(|harvest| harvest.name.clone());
                    (name, stock.quantity, stock.earlier)
                })
                .collect()
        })
}

#[tokio::test]
async fn the_preview_shows_the_companys_grain_outside_the_harvest() {
    let mut example = example();
    let another = |name: &str, starts_on: &str| HarvestInfo {
        id: Uuid::now_v7(),
        name: name.to_string(),
        starts_on: date(starts_on),
        ..example.kit.harvest.clone()
    };
    let later = another("Soja de inverno", "2026-05-01");
    let ahead = another("Soja futura", "2999-09-01");
    example.kit.ports.harvests = Arc::new(
        FakeHarvestCatalog::default()
            .with(example.kit.company_id, example.kit.harvest.clone())
            .with(example.kit.company_id, example.kit.old_harvest.clone())
            .with(example.kit.company_id, later.clone())
            .with(example.kit.company_id, ahead.clone()),
    );
    let kit = &example.kit;
    for (owner, harvest_id, count) in [
        (None, Some(kit.harvest.id), 10),
        (None, Some(later.id), 30),
        (None, Some(kit.old_harvest.id), 40),
        (None, Some(ahead.id), 50),
        (None, Some(Uuid::now_v7()), 60),
        (None, None, 100),
        (Some(kit.producer), None, 70),
        (Some(kit.producer), Some(kit.old_harvest.id), 80),
    ] {
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            owner,
            harvest_id,
            sacks(count),
        );
    }
    kit.stock
        .set(kit.company_id, kit.corn.id, None, None, sacks(20));
    kit.stock
        .set(Uuid::now_v7(), kit.soybean.id, None, None, sacks(90));

    assert_eq!(
        outside(kit, &example.owner).await,
        Some(vec![
            (None, sacks(100), true),
            (Some("Soja 2024/25".to_string()), sacks(40), true),
            (Some("Soja de inverno".to_string()), sacks(30), false),
        ])
    );
    let view = preview(kit, &example.owner).await.unwrap();
    assert_eq!(
        view.products[0].product.missing_quantity,
        Some(20_799_000 - sacks(10)),
        "only the harvest's own balance enters the account"
    );
}

#[tokio::test]
async fn a_balance_below_zero_is_no_grain_outside_the_harvest() {
    let example = example();
    let kit = &example.kit;
    for harvest_id in [None, Some(kit.old_harvest.id)] {
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            None,
            harvest_id,
            -sacks(100),
        );
    }

    assert_eq!(outside(kit, &example.owner).await, Some(Vec::new()));
}

#[tokio::test]
async fn the_grain_outside_the_harvest_is_only_for_who_reads_the_balances() {
    let example = example();
    let kit = &example.kit;
    kit.stock
        .set(kit.company_id, kit.soybean.id, None, None, sacks(100));

    let closes = kit.member(&["harvest_closing:create"]);
    let reads_too = kit.member(&["harvest_closing:create", "stock_balance:read"]);

    assert_eq!(outside(kit, &closes).await, None);
    assert_eq!(
        outside(kit, &reads_too).await,
        Some(vec![(None, sacks(100), true)])
    );
}

fn soybean_stock(kit: &Kit, grams: i64) {
    kit.stock.set(
        kit.company_id,
        kit.soybean.id,
        None,
        Some(kit.harvest.id),
        grams,
    );
}

fn ticket_ids(view: &ClosingView) -> Vec<Uuid> {
    view.tickets
        .iter()
        .map(|line| line.ticket.ticket_id)
        .collect()
}

fn loads(view: &ClosingView) -> Vec<(Uuid, Option<RefusedLoad>)> {
    view.tickets
        .iter()
        .map(|line| (line.ticket.ticket_id, line.ticket.refused))
        .collect()
}

fn leaving_out(kit: &Kit, ticket_id: Uuid) -> Vec<ClosingInput> {
    vec![ClosingInput {
        excluded_ticket_ids: vec![ticket_id],
        ..waiting_entry(kit).remove(0)
    }]
}

#[tokio::test]
async fn covering_with_an_entry_keeps_the_loads_refused_and_out_of_the_result() {
    let example = example_of("soybean");
    let kit = &example.kit;
    soybean_stock(kit, 6_000_000);

    let shown = preview(kit, &example.owner).await.unwrap();
    let view = close(kit, &example.owner, waiting_entry(kit))
        .await
        .unwrap();

    let proposed = &shown.closing.products()[0];
    assert_eq!(proposed.missing_quantity, Some(14_799_000));
    assert_eq!(proposed.surplus, Default::default());
    assert_eq!(
        ticket_ids(&shown),
        [example.ticket_1201, example.ticket_1202]
    );
    let kept = &view.closing.products()[0];
    assert_eq!(kept.missing_quantity, Some(14_799_000));
    assert_eq!(kept.surplus, Default::default());
    assert_eq!(view.closing.total_result(), Some(1_900_000));
    let refused = [
        (example.ticket_1201, Some(RefusedLoad::LacksEntry)),
        (example.ticket_1202, Some(RefusedLoad::LacksEntry)),
    ];
    assert_eq!(loads(&view), refused);
    assert_eq!(view.tickets[1].scale_code.as_deref(), Some("1202"));
    assert!(closed_events(kit).is_empty());
    let actions = kit.store.actions();
    let after = actions
        .iter()
        .find(|action| action.action == "finance.harvest_closing.close")
        .and_then(|action| action.after.as_ref())
        .unwrap();
    assert_eq!(after["products"][0]["missing_quantity"], 14_799_000);
    assert_eq!(after["tickets"][0]["refused"], "lacks_entry");
}

#[tokio::test]
async fn soybean_closes_without_a_price() {
    let example = example_of("soybean");

    let view = close(&example.kit, &example.owner, waiting_entry(&example.kit))
        .await
        .unwrap();

    assert_eq!(
        view.closing.products()[0].missing_quantity,
        Some(20_799_000)
    );
}

#[tokio::test]
async fn soybean_loads_within_the_stock_are_reposted_and_nothing_is_missing() {
    let example = example_of("soybean");
    let kit = &example.kit;
    soybean_stock(kit, 20_799_000);

    let view = close(kit, &example.owner, leaving_out(kit, example.ticket_1202))
        .await
        .unwrap();

    assert_eq!(view.closing.products()[0].missing_quantity, Some(0));
    assert_eq!(
        loads(&view),
        [
            (example.ticket_1201, None),
            (example.ticket_1202, Some(RefusedLoad::LeftOut)),
        ]
    );
    let event = &closed_events(kit)[0];
    assert_eq!(event.surplus[0].quantity, 0);
    assert_eq!(event.surplus[0].ticket_ids, [example.ticket_1201]);
}

#[tokio::test]
async fn a_soybean_load_left_out_is_named_apart_and_never_asks_for_an_entry() {
    let example = example_of("soybean");
    let kit = &example.kit;
    soybean_stock(kit, 15_000_000);

    let view = close(kit, &example.owner, leaving_out(kit, example.ticket_1202))
        .await
        .unwrap();

    assert_eq!(view.closing.products()[0].missing_quantity, Some(0));
    assert_eq!(
        loads(&view),
        [
            (example.ticket_1201, None),
            (example.ticket_1202, Some(RefusedLoad::LeftOut)),
        ]
    );
    let events = closed_events(kit);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].surplus[0].ticket_ids, [example.ticket_1201]);

    reopen(
        kit,
        &example.owner,
        view.closing.id(),
        "Entrada registrada depois do fechamento",
    )
    .await
    .unwrap();
    soybean_stock(kit, 5_799_000);
    let second = close(kit, &example.owner, Vec::new()).await.unwrap();

    assert_eq!(second.closing.products()[0].missing_quantity, Some(0));
    assert_eq!(loads(&second), [(example.ticket_1202, None)]);
}

#[tokio::test]
async fn a_lacking_load_of_a_closed_month_does_not_stop_the_closing_that_only_names_it() {
    let example = example_of("soybean");
    let kit = &example.kit;
    kit.store.close_month(kit.company_id, date("2026-04-01"));

    let view = close(kit, &example.owner, waiting_entry(kit))
        .await
        .unwrap();

    assert!(
        view.tickets
            .iter()
            .all(|line| line.ticket.refused.is_some())
    );
}

#[tokio::test]
async fn soybean_with_only_refused_loads_shows_the_missing_entry() {
    let kit = kit_of("soybean");
    let ticket = refuse(
        &kit,
        "1201",
        15_000_000,
        "2026-04-22T10:00:00Z",
        Some(kit.harvest.id),
    );
    let without_harvest = refuse(&kit, "1202", 5_799_000, "2026-04-23T10:00:00Z", None);

    let shown = preview(&kit, &kit.owner()).await.unwrap();
    let view = close(&kit, &kit.owner(), waiting_entry(&kit))
        .await
        .unwrap();

    for closing in [&shown, &view] {
        assert_eq!(closing.products.len(), 1);
        assert_eq!(
            closing.products[0].product.missing_quantity,
            Some(20_799_000)
        );
        assert_eq!(closing.products[0].product.surplus, Default::default());
        assert_eq!(
            loads(closing),
            [
                (ticket, Some(RefusedLoad::LacksEntry)),
                (without_harvest, Some(RefusedLoad::LacksEntry)),
            ]
        );
    }
    assert!(closed_events(&kit).is_empty());
}

#[tokio::test]
async fn soybean_with_every_load_left_out_still_names_them_and_misses_nothing() {
    let kit = kit_of("soybean");
    let ticket = refuse(&kit, "1201", 15_000_000, "2026-04-22T10:00:00Z", None);

    let view = close(&kit, &kit.owner(), leaving_out(&kit, ticket))
        .await
        .unwrap();

    assert_eq!(view.products[0].product.missing_quantity, Some(0));
    assert_eq!(loads(&view), [(ticket, Some(RefusedLoad::LeftOut))]);
    assert!(closed_events(&kit).is_empty());
}

#[tokio::test]
async fn a_soybean_load_left_out_beside_others_beyond_the_stock_is_not_counted() {
    let example = example_of("soybean");
    let kit = &example.kit;

    let view = close(kit, &example.owner, leaving_out(kit, example.ticket_1202))
        .await
        .unwrap();

    assert_eq!(
        view.closing.products()[0].missing_quantity,
        Some(15_000_000)
    );
    assert_eq!(
        loads(&view),
        [
            (example.ticket_1201, Some(RefusedLoad::LacksEntry)),
            (example.ticket_1202, Some(RefusedLoad::LeftOut)),
        ]
    );
}

#[tokio::test]
async fn without_refused_loads_soybean_with_no_figures_has_no_line() {
    let kit = kit_of("soybean");

    let shown = preview(&kit, &kit.owner()).await.unwrap();

    assert!(shown.products.is_empty());
}

#[tokio::test]
async fn after_a_reopening_the_soybean_loads_left_refused_are_proposed_again() {
    let example = example_of("soybean");
    let kit = &example.kit;
    let first = close(kit, &example.owner, waiting_entry(kit))
        .await
        .unwrap();
    reopen(
        kit,
        &example.owner,
        first.closing.id(),
        "Entrada registrada depois do fechamento",
    )
    .await
    .unwrap();
    soybean_stock(kit, 20_799_000);

    let second = close(kit, &example.owner, Vec::new()).await.unwrap();

    let product = &second.closing.products()[0];
    assert_eq!(product.missing_quantity, Some(0));
    assert_eq!(product.carried_surplus_quantity, 0);
    assert_eq!(
        ticket_ids(&second),
        [example.ticket_1201, example.ticket_1202]
    );
}

#[tokio::test]
async fn each_product_of_the_harvest_has_its_own_choice() {
    let example = example_of("soybean");
    let kit = &example.kit;
    kit.stock.set(
        kit.company_id,
        kit.corn.id,
        Some(kit.producer),
        Some(kit.harvest.id),
        sacks(10),
    );
    let corn_ticket = Uuid::now_v7();
    kit.tickets.refuse(
        kit.company_id,
        Some(kit.harvest.id),
        RefusedExit {
            id: corn_ticket,
            scale_code: "1401".to_string(),
            product_id: kit.corn.id,
            quantity_grams: 6_000_000,
            customer_id: Some(kit.buyer),
            second_weighing_at: moment("2026-04-22T10:00:00Z"),
            old_one_in_review: false,
        },
    );
    let corn_priced = ClosingInput {
        product_id: kit.corn.id,
        ..priced(kit, 6_000).remove(0)
    };
    let soybean_covered = waiting_entry(kit).remove(0);

    let view = close(kit, &example.owner, vec![corn_priced, soybean_covered])
        .await
        .unwrap();

    let of = |product_id: Uuid| {
        view.closing
            .products()
            .iter()
            .find(|product| product.product_id == product_id)
            .unwrap()
    };
    assert_eq!(of(kit.corn.id).surplus.quantity, 6_000_000);
    assert_eq!(of(kit.corn.id).missing_quantity, None);
    assert_eq!(of(kit.soybean.id).surplus.quantity, 0);
    assert_eq!(of(kit.soybean.id).missing_quantity, Some(20_799_000));
    let reposted: Vec<_> = loads(&view)
        .into_iter()
        .filter(|(_, refused)| refused.is_none())
        .collect();
    assert_eq!(reposted, [(corn_ticket, None)]);
    let event = &closed_events(kit)[0];
    assert_eq!(event.surplus.len(), 1);
    assert_eq!(event.surplus[0].product_id, kit.corn.id);
}

#[tokio::test]
async fn the_owner_takes_soybean_beyond_the_stock_as_a_sobra_like_any_grain() {
    let example = example_of("soybean");
    let kit = &example.kit;

    let view = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();

    let kept = &view.closing.products()[0];
    assert_eq!(kept.surplus.quantity, 20_799_000);
    assert_eq!(kept.surplus.value, 4_159_800);
    assert_eq!(kept.missing_quantity, None);
    assert_eq!(view.closing.total_result(), Some(6_059_800));
    assert_eq!(
        loads(&view),
        [(example.ticket_1201, None), (example.ticket_1202, None)]
    );
    assert_eq!(closed_events(kit)[0].surplus[0].quantity, 20_799_000);
}

#[tokio::test]
async fn corn_beyond_the_stock_may_wait_for_its_entry_without_a_sobra() {
    let example = example();
    let kit = &example.kit;

    let view = close(kit, &example.owner, waiting_entry(kit))
        .await
        .unwrap();

    let kept = &view.closing.products()[0];
    assert_eq!(kept.missing_quantity, Some(20_799_000));
    assert_eq!(kept.surplus, Default::default());
    assert_eq!(view.closing.total_result(), Some(1_900_000));
    assert!(closed_events(kit).is_empty());
}

#[tokio::test]
async fn grain_beyond_the_stock_without_a_choice_does_not_close() {
    for subcategory in ["corn", "soybean"] {
        let example = example_of(subcategory);
        let kit = &example.kit;
        for chosen in [None, Some("sobra")] {
            let products = vec![ClosingInput {
                beyond_stock: chosen.map(str::to_string),
                ..priced(kit, 12_000).remove(0)
            }];
            match close(kit, &example.owner, products).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                    assert_eq!(field, "products.0.beyond_stock");
                    assert_eq!(
                        message,
                        format!(
                            "Escolha “Sobra técnica” ou “Cobrir com entrada” para {}.",
                            kit.soybean.name
                        )
                    );
                }
                other => panic!("expected invalid, got {:?}", other.map(|view| view.closing)),
            }
        }
        assert!(kit.store.state().harvest_closings.is_empty());
        assert!(kit.store.events().is_empty());
    }
}

fn moved(result: Result<ClosingView, UseCaseError>) {
    match result {
        Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
            assert_eq!(field, "products.0.beyond_stock");
            assert!(message.contains("mudou"), "{message}");
        }
        other => panic!("expected invalid, got {:?}", other.map(|view| view.closing)),
    }
}

#[tokio::test]
async fn a_load_refused_after_the_preview_closes_nothing_until_it_is_seen() {
    for surplus in [true, false] {
        let example = example_of("soybean");
        let kit = &example.kit;
        let commits = kit.store.commits();
        let choice = || {
            if surplus {
                priced(kit, 12_000)
            } else {
                waiting_entry(kit)
            }
        };
        let seen = as_seen(kit, &example.owner, choice()).await;
        assert_eq!(seen[0].beyond_stock_quantity, Some(20_799_000));
        refuse(
            kit,
            "1203",
            3_000_000,
            "2026-04-24T10:00:00Z",
            Some(kit.harvest.id),
        );

        moved(close(kit, &example.owner, seen).await);

        assert_eq!(kit.store.commits(), commits);
        let closed = close(kit, &example.owner, choice()).await.unwrap();
        let product = &closed.closing.products()[0];
        assert_eq!(
            product.surplus.quantity + product.missing_quantity.unwrap_or(0),
            23_799_000
        );
    }
}

#[tokio::test]
async fn a_load_no_longer_refused_after_the_preview_closes_nothing_until_it_is_seen() {
    for surplus in [true, false] {
        let example = example_of("soybean");
        let kit = &example.kit;
        let commits = kit.store.commits();
        let choice = || {
            if surplus {
                priced(kit, 12_000)
            } else {
                waiting_entry(kit)
            }
        };
        let seen = as_seen(kit, &example.owner, choice()).await;

        // The entry that was missing arrives: it covers both loads.
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            None,
            Some(kit.harvest.id),
            30_000_000,
        );
        moved(close(kit, &example.owner, seen.clone()).await);
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            None,
            Some(kit.harvest.id),
            0,
        );
        kit.tickets.clear_refused();
        moved(close(kit, &example.owner, seen).await);

        assert_eq!(kit.store.commits(), commits);
    }
}

#[tokio::test]
async fn a_product_left_without_loads_or_figures_closes_nothing_until_it_is_seen() {
    let kit = kit_of("soybean");
    let owner = kit.owner();
    refuse(&kit, "1201", 15_000_000, "2026-04-22T10:00:00Z", None);
    let commits = kit.store.commits();
    let seen = as_seen(&kit, &owner, waiting_entry(&kit)).await;
    kit.tickets.clear_refused();

    moved(close(&kit, &owner, seen).await);

    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn a_choice_without_the_quantity_seen_closes_nothing() {
    let example = example_of("soybean");
    let kit = &example.kit;
    let commits = kit.store.commits();
    let unseen = ClosingInput {
        beyond_stock_quantity: Some(0),
        ..priced(kit, 12_000).remove(0)
    };

    moved(close(kit, &example.owner, vec![unseen]).await);

    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn a_member_closes_without_a_choice_when_nothing_went_beyond_the_stock() {
    let example = example();
    let kit = &example.kit;
    soybean_stock(kit, 20_799_000);

    let view = close(kit, &kit.member(&["harvest_closing:create"]), Vec::new())
        .await
        .unwrap();

    assert_eq!(view.closing.products()[0].missing_quantity, Some(0));
    assert_eq!(closed_events(kit)[0].surplus[0].quantity, 0);
}

#[tokio::test]
async fn the_companys_own_negative_becomes_a_sobra_without_any_load() {
    let example = example();
    let kit = &example.kit;
    kit.tickets.clear_refused();
    soybean_stock(kit, -6_000_000);

    let shown = preview(kit, &example.owner).await.unwrap();
    let view = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();

    assert_eq!(
        shown.closing.products()[0].missing_quantity,
        Some(6_000_000)
    );
    let kept = &view.closing.products()[0];
    assert_eq!(kept.figures.company_stock, -6_000_000);
    assert_eq!(kept.surplus.quantity, 6_000_000);
    assert_eq!(kept.surplus.value, 1_200_000);
    let event = &closed_events(kit)[0];
    assert_eq!(event.surplus[0].quantity, 6_000_000);
    assert!(event.surplus[0].ticket_ids.is_empty());
}

#[tokio::test]
async fn the_companys_own_negative_waiting_for_an_entry_asks_nothing_of_the_stock() {
    let example = example();
    let kit = &example.kit;
    kit.tickets.clear_refused();
    soybean_stock(kit, -6_000_000);

    let view = close(kit, &example.owner, waiting_entry(kit))
        .await
        .unwrap();

    let kept = &view.closing.products()[0];
    assert_eq!(kept.missing_quantity, Some(6_000_000));
    assert_eq!(kept.surplus, Default::default());
    assert!(closed_events(kit).is_empty());
}

#[tokio::test]
async fn the_companys_own_negative_and_the_refused_loads_are_one_quantity() {
    let example = example();
    let kit = &example.kit;
    soybean_stock(kit, -6_000_000);

    let view = close(kit, &example.owner, priced(kit, 12_000))
        .await
        .unwrap();

    assert_eq!(view.closing.products()[0].surplus.quantity, 26_799_000);
    let event = &closed_events(kit)[0];
    assert_eq!(event.surplus.len(), 1);
    assert_eq!(event.surplus[0].quantity, 26_799_000);
    assert_eq!(event.surplus[0].ticket_ids.len(), 2);
}
