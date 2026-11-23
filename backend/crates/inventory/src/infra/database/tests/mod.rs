mod harvests;
mod movements;
mod negative_grain;
mod negative_grain_qa;
mod products;
mod qa;
mod qa_summaries;
mod qa_wave_2;
mod qa_wave_3;
mod queries;
mod summaries;
mod tickets;
mod wave_3;

use chrono::Utc;
use shared_kernel::Caller;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::MovementKind;
use sqlx::PgPool;
use uuid::Uuid;

use super::{PgHarvestRepository, PgMovementRepository, PgProductRepository};
use crate::application::repositories::{
    HarvestRepository, MovementAction, MovementRepository, Outcome, ProductRepository, Refusal,
    WriteExtra, fixed_events,
};
use crate::enterprise::entities::{Harvest, Movement, MovementDraft, MovementLine, Product};
use crate::enterprise::value_objects::MovementOrigin;

pub(super) fn action(entity_id: Uuid) -> ActionPerformed {
    ActionPerformed::new(&Caller::system(None), "inventory.test", "test", entity_id)
}

pub(super) fn boxed(entity_id: Uuid) -> MovementAction {
    let action = action(entity_id);
    Box::new(move |_| vec![action])
}

pub(super) fn refusal<T>(
    outcome: Result<Outcome<T>, shared_kernel::RepositoryError>,
) -> Option<Refusal> {
    match outcome {
        Ok(Outcome::Refused(refusal)) => Some(refusal),
        _ => None,
    }
}

pub(super) fn done<T>(outcome: Result<Outcome<T>, shared_kernel::RepositoryError>) -> T {
    match outcome {
        Ok(Outcome::Done(value)) => value,
        Ok(Outcome::Refused(refusal)) => panic!("refused: {refusal:?}"),
        Err(error) => panic!("failed: {error}"),
    }
}

pub(super) async fn outbox_types(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT event_type FROM outbox.events ORDER BY created_at, id")
        .fetch_all(pool)
        .await
        .unwrap()
}

pub(super) async fn saved_product(pool: &PgPool, product: Product) -> Product {
    done(
        PgProductRepository::new(pool.clone())
            .register(&product, &action(product.id()))
            .await,
    );
    product
}

pub(super) async fn saved_harvest(pool: &PgPool, harvest: Harvest) -> Harvest {
    done(
        PgHarvestRepository::new(pool.clone())
            .register(&harvest, &action(harvest.id()))
            .await,
    );
    harvest
}

pub(super) fn single(
    kind: MovementKind,
    company_id: Uuid,
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    quantity: i64,
    cost: i64,
) -> Movement {
    Movement::new(
        MovementDraft {
            company_id,
            kind,
            origin: MovementOrigin::Manual,
            transfer_purpose: None,
            reason: matches!(kind, MovementKind::Adjustment | MovementKind::Loss)
                .then(|| "Teste".to_string()),
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now() - chrono::Duration::minutes(1),
            grain: false,
            lines: vec![MovementLine::new(
                1, company_id, product_id, owner_id, harvest_id, quantity, cost,
            )],
        },
        Utc::now(),
    )
    .unwrap()
}

pub(super) async fn registered(pool: &PgPool, movement: Movement) -> Movement {
    let id = movement.id();
    done(
        PgMovementRepository::new(pool.clone())
            .register(
                vec![movement],
                boxed(id),
                fixed_events(vec![]),
                WriteExtra::default(),
            )
            .await,
    )
    .remove(0)
}

pub(super) async fn balance(
    pool: &PgPool,
    company_id: Uuid,
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
) -> Option<(i64, i64)> {
    sqlx::query_as(
        "SELECT quantity, value FROM inventory.stock_balances \
         WHERE company_id = $1 AND product_id = $2 \
           AND owner_id IS NOT DISTINCT FROM $3 AND harvest_id IS NOT DISTINCT FROM $4",
    )
    .bind(company_id)
    .bind(product_id)
    .bind(owner_id)
    .bind(harvest_id)
    .fetch_optional(pool)
    .await
    .unwrap()
}
