use chrono::Utc;
use shared_kernel::events::{
    EventEnvelope, InputPurchaseItem, InputPurchaseRegistered, MovementRegistered,
    TicketStockPosted, TicketStockRejected, TicketStockRequested, TicketStockReversalRejected,
    TicketStockReversalRequested, TicketStockReversed,
};
use shared_kernel::value_objects::TicketStockKind;
use shared_kernel::{Caller, PageRequest};
use uuid::Uuid;

use super::delivered::{World, world};
use super::*;
use crate::application::repositories::traits::movement_repository::{
    MovementFilter, MovementRepository,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::repositories::traits::residue_setting_repository::{
    ResidueSettingChange, ResidueSettingRepository,
};
use crate::application::usecases::fixtures::soybean_residue;
use crate::enterprise::entities::product::Product;
use crate::enterprise::entities::residue_setting::ResidueSetting;
use crate::enterprise::value_objects::movement::origin::OriginKind;
use crate::infra::database::export::export_company;
use crate::infra::database::testing::action;

/// The product chosen for the soybean's residue.
async fn residue_product(world: &World) -> Product {
    let residue = soybean_residue(world.company_id);
    PgProductRepository::new(world.pool.clone())
        .register(&residue, &action(residue.id()))
        .await
        .unwrap();
    PgResidueSettingRepository::new(world.pool.clone())
        .save(
            world.company_id,
            &[ResidueSettingChange {
                setting: ResidueSetting::restore(world.soybean.id(), Some(residue.id())),
                expected_residue_product_id: None,
            }],
            &[],
        )
        .await
        .unwrap();
    residue
}

fn cleaned(world: &World, impurity: i64) -> TicketStockRequested {
    TicketStockRequested {
        impurity_grams: Some(impurity),
        ..world.ticket(TicketStockKind::Entry, 33_700)
    }
}

fn own_exit(world: &World, product: &Product, grams: i64) -> TicketStockRequested {
    TicketStockRequested {
        product_id: product.id(),
        owner_id: None,
        ..world.ticket(TicketStockKind::Exit, grams)
    }
}

async fn post(world: &World, ticket: &TicketStockRequested) -> TicketStockPosted {
    world.deliver(ticket).await;
    world.published::<TicketStockPosted>().await.pop().unwrap()
}

fn undo(world: &World, posted: &TicketStockPosted) -> TicketStockReversalRequested {
    TicketStockReversalRequested {
        ticket_id: posted.ticket_id,
        company_id: world.company_id,
        movement_id: posted.movement_id,
        residue_movement_id: posted.residue.map(|residue| residue.movement_id),
    }
}

fn sent<E: shared_kernel::events::Event>(event: &E) -> EventEnvelope {
    EventEnvelope::new(&Caller::system(None), event)
}

/// One delivery; `false` when it failed and the outbox would deliver it again.
async fn handled(world: &World, envelope: &EventEnvelope) -> bool {
    world
        .subscribers
        .iter()
        .find(|subscriber| subscriber.event_type() == envelope.event_type)
        .unwrap()
        .handle(envelope)
        .await
        .is_ok()
}

#[sqlx::test(migrations = false)]
async fn a_load_and_its_residue_enter_once_and_leave_together_once(pool: PgPool) {
    let world = world(pool).await;
    let residue = residue_product(&world).await;

    let posted = post(&world, &cleaned(&world, 600)).await;

    let entered = posted.residue.unwrap();
    assert_eq!(
        (entered.product_id, entered.quantity_grams),
        (residue.id(), 600)
    );
    assert_eq!(
        world.balance(&world.soybean, Some(world.joao)).await,
        (33_700, 0)
    );
    assert_eq!(world.balance(&residue, None).await, (600, 0));
    assert_eq!(world.published::<TicketStockPosted>().await.len(), 1);
    assert_eq!(world.movements().await.total, 2);

    world.deliver(&undo(&world, &posted)).await;
    world.deliver(&undo(&world, &posted)).await;

    assert_eq!(
        world.balance(&world.soybean, Some(world.joao)).await,
        (0, 0)
    );
    assert_eq!(world.balance(&residue, None).await, (0, 0));
    assert_eq!(world.movements().await.total, 4);
    let reversed = world.published::<TicketStockReversed>().await;
    assert_eq!(reversed.len(), 2);
    assert_eq!(reversed[0], reversed[1]);
    let of_the_residue: Vec<_> = world
        .published::<MovementRegistered>()
        .await
        .into_iter()
        .filter(|event| event.product_id == residue.id())
        .collect();
    assert_eq!(of_the_residue.len(), 2);
    for event in &of_the_residue {
        assert_eq!(event.category, "animal_feed");
        assert_eq!(event.source_ticket_id, None);
        assert_eq!(event.residue_of_ticket_id, Some(posted.ticket_id));
    }
    assert_eq!(of_the_residue[1].reverses_id, Some(entered.movement_id));
    assert_eq!(
        reversed[0].residue_reversal_id,
        Some(of_the_residue[1].movement_id)
    );
}

#[sqlx::test(migrations = false)]
async fn the_residue_is_read_apart_from_the_grain_in_the_movements_and_in_the_export(pool: PgPool) {
    let world = world(pool).await;
    let residue = residue_product(&world).await;
    let posted = post(&world, &cleaned(&world, 600)).await;

    let listed = PgMovementRepository::with_open_months(world.pool.clone())
        .list(
            world.company_id,
            &MovementFilter {
                origin: Some(OriginKind::TicketResidue),
                origin_id: Some(posted.ticket_id),
                ..MovementFilter::default()
            },
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    let files = export_company(&world.pool, world.company_id).await.unwrap();

    assert_eq!(listed.total, 1);
    assert_eq!(listed.items[0].id(), posted.residue.unwrap().movement_id);
    assert_eq!(listed.items[0].first_line().product_id(), residue.id());
    let movements = files
        .iter()
        .find(|file| file.path() == "estoque/movimentos.csv")
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(movements.bytes())
            .matches("Resíduo da limpeza")
            .count(),
        1
    );
}

#[sqlx::test(migrations = false)]
async fn a_sold_residue_goes_below_zero_only_when_its_ticket_is_undone_and_the_relaunch_covers_it(
    pool: PgPool,
) {
    let world = world(pool).await;
    let residue = residue_product(&world).await;
    let posted = post(&world, &cleaned(&world, 600)).await;
    world.deliver(&own_exit(&world, &residue, 500)).await;
    world.deliver(&own_exit(&world, &residue, 101)).await;
    assert_eq!(world.published::<TicketStockRejected>().await.len(), 1);

    world.deliver(&undo(&world, &posted)).await;

    assert_eq!(world.balance(&residue, None).await, (-500, 0));
    world.deliver(&own_exit(&world, &residue, 1)).await;
    assert_eq!(world.published::<TicketStockRejected>().await.len(), 2);

    let relaunched = post(
        &world,
        &TicketStockRequested {
            ticket_id: posted.ticket_id,
            ..cleaned(&world, 450)
        },
    )
    .await;

    assert_eq!(relaunched.residue.unwrap().quantity_grams, 450);
    assert_eq!(world.balance(&residue, None).await, (-50, 0));
}

#[sqlx::test(migrations = false)]
async fn undoing_a_ticket_keeps_the_value_of_what_was_bought_of_the_same_product(pool: PgPool) {
    let world = world(pool).await;
    let residue = residue_product(&world).await;
    world
        .deliver(&InputPurchaseRegistered {
            input_purchase_id: Uuid::now_v7(),
            input_receipt_id: None,
            company_id: world.company_id,
            occurred_at: Utc::now(),
            items: vec![InputPurchaseItem {
                product_id: residue.id(),
                quantity: 1_000,
                cost: 50_000,
            }],
        })
        .await;
    let posted = post(&world, &cleaned(&world, 600)).await;
    assert_eq!(world.balance(&residue, None).await, (1_600, 50_000));

    world.deliver(&undo(&world, &posted)).await;

    assert_eq!(world.balance(&residue, None).await, (1_000, 50_000));
}

#[sqlx::test(migrations = false)]
async fn a_refused_undo_takes_neither_the_grain_nor_the_residue(pool: PgPool) {
    let world = world(pool).await;
    let residue = residue_product(&world).await;
    let posted = post(&world, &cleaned(&world, 600)).await;
    world
        .deliver(&world.ticket(TicketStockKind::Exit, 30_000))
        .await;

    world.deliver(&undo(&world, &posted)).await;

    let rejected = world.published::<TicketStockReversalRejected>().await;
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].code, "insufficient_stock");
    assert_eq!(
        world.balance(&world.soybean, Some(world.joao)).await,
        (3_700, 0)
    );
    assert_eq!(world.balance(&residue, None).await, (600, 0));
    assert_eq!(world.movements().await.total, 3);
}

#[sqlx::test(migrations = false)]
async fn in_a_closed_month_no_residue_enters_and_none_leaves(pool: PgPool) {
    let world = world(pool).await;
    let residue = residue_product(&world).await;
    let posted = post(&world, &cleaned(&world, 600)).await;
    for (company_id, month) in world.movements().await.items[0].periods() {
        world.closed_months.close(company_id, month);
    }

    world.deliver(&undo(&world, &posted)).await;
    world.deliver(&cleaned(&world, 300)).await;

    let undos = world.published::<TicketStockReversalRejected>().await;
    let loads = world.published::<TicketStockRejected>().await;
    assert_eq!((undos.len(), loads.len()), (1, 1));
    assert_eq!(
        (undos[0].code.as_str(), loads[0].code.as_str()),
        ("period_closed", "period_closed")
    );
    assert_eq!(world.balance(&residue, None).await, (600, 0));
    assert_eq!(world.movements().await.total, 2);
}

#[sqlx::test(migrations = false)]
async fn two_loads_at_once_add_their_residues(pool: PgPool) {
    let world = world(pool).await;
    let residue = residue_product(&world).await;
    let (one, other) = (cleaned(&world, 600), cleaned(&world, 300));

    tokio::join!(world.deliver(&one), world.deliver(&other));

    assert_eq!(world.balance(&residue, None).await, (900, 0));
    assert_eq!(world.movements().await.total, 4);
}

#[sqlx::test(migrations = false)]
async fn two_undos_at_once_take_the_residue_back_once(pool: PgPool) {
    let world = world(pool).await;
    let residue = residue_product(&world).await;
    let posted = post(&world, &cleaned(&world, 600)).await;
    let (one, other) = (sent(&undo(&world, &posted)), sent(&undo(&world, &posted)));

    let (first, second) = tokio::join!(handled(&world, &one), handled(&world, &other));

    assert!(first || second);
    for (done, envelope) in [(first, &one), (second, &other)] {
        assert!(done || handled(&world, envelope).await);
    }
    assert_eq!(
        world.balance(&world.soybean, Some(world.joao)).await,
        (0, 0)
    );
    assert_eq!(world.balance(&residue, None).await, (0, 0));
    assert_eq!(world.movements().await.total, 4);
    let reversed = world.published::<TicketStockReversed>().await;
    assert_eq!(reversed.len(), 2);
    assert_eq!(reversed[0], reversed[1]);
}

#[sqlx::test(migrations = false)]
async fn an_undo_and_a_sale_of_the_residue_at_once_never_lose_a_gram(pool: PgPool) {
    let world = world(pool).await;
    let residue = residue_product(&world).await;
    let posted = post(&world, &cleaned(&world, 600)).await;
    let (undone, sold) = (
        sent(&undo(&world, &posted)),
        sent(&own_exit(&world, &residue, 600)),
    );

    let done = tokio::join!(handled(&world, &undone), handled(&world, &sold));

    assert_eq!(done, (true, true));
    let refused = world.published::<TicketStockRejected>().await.len();
    let left = if refused == 1 { 0 } else { -600 };
    assert_eq!(world.balance(&residue, None).await, (left, 0));
}
