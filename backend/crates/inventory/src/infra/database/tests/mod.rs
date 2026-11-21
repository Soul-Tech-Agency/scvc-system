mod harvests;
mod movements;
mod products;
mod qa;
mod queries;

use chrono::Utc;
use shared_kernel::Caller;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::MovementKind;
use sqlx::PgPool;
use uuid::Uuid;

use super::{PgHarvestRepository, PgMovementRepository, PgProductRepository};
use crate::application::repositories::{HarvestRepository, MovementRepository, ProductRepository};
use crate::enterprise::entities::{Harvest, Movement, MovementDraft, MovementLine, Product};
use crate::enterprise::value_objects::MovementOrigin;

pub(super) fn action(entity_id: Uuid) -> ActionPerformed {
    ActionPerformed::new(&Caller::system(None), "inventory.test", "test", entity_id)
}

pub(super) async fn outbox_types(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT event_type FROM outbox.events ORDER BY created_at, id")
        .fetch_all(pool)
        .await
        .unwrap()
}

pub(super) async fn saved_product(pool: &PgPool, product: Product) -> Product {
    PgProductRepository::new(pool.clone())
        .register(&product, &action(product.id()))
        .await
        .unwrap();
    product
}

pub(super) async fn saved_harvest(pool: &PgPool, harvest: Harvest) -> Harvest {
    PgHarvestRepository::new(pool.clone())
        .register(&harvest, &action(harvest.id()))
        .await
        .unwrap();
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
    PgMovementRepository::new(pool.clone())
        .register(vec![movement], &action(id), &[])
        .await
        .unwrap()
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
