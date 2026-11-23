mod aliases;
mod qa_http;
mod qa_summaries;
mod scales;
mod stock;
mod summaries;
mod tickets;

use std::sync::Arc;

use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, Caller};
use sqlx::PgPool;
use uuid::Uuid;

use super::{PgAliasRepository, PgScaleRepository, PgTicketRepository};
use crate::application::repositories::{Outcome, ScaleRepository};
use crate::application::usecases::support::owner;
use crate::application::usecases::ticket::register::tests::request;
use crate::application::usecases::ticket::register::{
    RegisterTicketRequest, RegisterTicketUseCase,
};
use crate::enterprise::entities::{Scale, Ticket};

pub(super) fn action(entity_id: Uuid) -> shared_kernel::events::ActionPerformed {
    shared_kernel::events::ActionPerformed::new(
        &Caller::system(None),
        "weighing.test",
        "test",
        entity_id,
    )
}

pub(super) async fn outbox_types(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT event_type FROM outbox.events ORDER BY created_at, id")
        .fetch_all(pool)
        .await
        .unwrap()
}

pub(super) async fn saved_scale(pool: &PgPool, company_id: Uuid) -> Scale {
    let scale = Scale::new(
        company_id,
        &format!("Balança {}", Uuid::now_v7()),
        Uuid::now_v7(),
    )
    .unwrap();
    assert_eq!(
        PgScaleRepository::new(pool.clone())
            .register(&scale, &action(scale.id()))
            .await
            .unwrap(),
        Outcome::Done(())
    );
    scale
}

pub(super) fn tickets(pool: &PgPool) -> Arc<PgTicketRepository> {
    Arc::new(PgTicketRepository::new(pool.clone()))
}

pub(super) fn aliases(pool: &PgPool) -> PgAliasRepository {
    PgAliasRepository::new(pool.clone())
}

pub(super) async fn register(
    pool: &PgPool,
    company_id: Uuid,
    request: RegisterTicketRequest,
) -> Ticket {
    RegisterTicketUseCase::new(tickets(pool))
        .handle(&owner(company_id), request)
        .await
        .unwrap()
        .data
}

pub(super) async fn registered(
    pool: &PgPool,
    company_id: Uuid,
    scale_id: Uuid,
    external_id: &str,
) -> Ticket {
    register(pool, company_id, request(scale_id, external_id)).await
}

pub(super) async fn link(
    pool: &PgPool,
    scale_id: Uuid,
    product: Option<Uuid>,
    producer: Option<Uuid>,
    own_stock: bool,
) {
    sqlx::query("UPDATE weighing.product_aliases SET product_id = $2 WHERE scale_id = $1")
        .bind(scale_id)
        .bind(product)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE weighing.participant_aliases SET partner_id = $2, own_stock = $3 WHERE scale_id = $1 AND partner_type = $4",
    )
    .bind(scale_id)
    .bind(producer)
    .bind(own_stock)
    .bind(PartnerType::Producer.as_str())
    .execute(pool)
    .await
    .unwrap();
}

pub(super) fn system(company_id: Uuid) -> Actor {
    Actor::system(None, company_id)
}
