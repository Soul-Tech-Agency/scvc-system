use std::time::Duration;

use chrono::Utc;
use shared_kernel::Caller;
use shared_kernel::events::InboxEntry;
use sqlx::PgPool;
use uuid::Uuid;

use super::{action, link, outbox_types, registered, saved_scale, system, tickets};
use crate::application::repositories::{Outcome, Refusal, TicketRepository};
use crate::application::usecases::alert::awaiting::{
    AlertAwaitingTicketsRequest, AlertAwaitingTicketsUseCase,
};
use crate::application::usecases::stock::apply::{
    ApplyStockResultRequest, ApplyStockResultUseCase,
};
use crate::application::usecases::stock::request::{
    RequestTicketStockRequest, RequestTicketStockUseCase,
};
use crate::enterprise::entities::StockResult;
use crate::enterprise::value_objects::StockStatus;

fn inbox() -> InboxEntry {
    InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "weighing.TicketStockPosted",
    }
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_job_requests_complete_tickets_oldest_first_and_inventory_answers_once(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await;
    let ticket = registered(&pool, company, scale.id(), "1").await;
    let job = RequestTicketStockUseCase::new(tickets(&pool));

    let waiting = job
        .handle(&Caller::system(None), RequestTicketStockRequest)
        .await
        .unwrap();
    link(&pool, scale.id(), Some(Uuid::now_v7()), None, true).await;
    let requested = job
        .handle(&Caller::system(None), RequestTicketStockRequest)
        .await
        .unwrap();
    let apply = ApplyStockResultUseCase::new(tickets(&pool));
    let movement = Uuid::now_v7();
    let entry = inbox();
    let first = apply
        .handle(
            &system(company),
            ApplyStockResultRequest {
                ticket_id: ticket.id(),
                result: StockResult::Posted(movement),
                inbox: entry.clone(),
            },
        )
        .await
        .unwrap();
    let replay = apply
        .handle(
            &system(company),
            ApplyStockResultRequest {
                ticket_id: ticket.id(),
                result: StockResult::Posted(movement),
                inbox: entry,
            },
        )
        .await
        .unwrap();

    assert_eq!((waiting.requested, requested.requested), (0, 1));
    assert!(first.applied && !replay.applied);
    let stored = tickets(&pool)
        .find_by_id(company, ticket.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.stock().status, StockStatus::Posted);
    assert_eq!(stored.stock().movement_id, Some(movement));
    let mut types = outbox_types(&pool).await;
    types.sort();
    assert_eq!(
        types,
        [
            "ActionPerformed",
            "ActionPerformed",
            "ActionPerformed",
            "ActionPerformed",
            "TicketStockRequested"
        ]
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_transition_from_another_status_changes_nothing_but_the_inbox(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await;
    let mut ticket = registered(&pool, company, scale.id(), "1").await;
    let repository = tickets(&pool);
    ticket.enter_stock(&crate::enterprise::entities::ticket::tests::links(
        Some(Uuid::now_v7()),
        Some(Uuid::now_v7()),
    ));
    let before = outbox_types(&pool).await.len();
    let entry = inbox();

    let saved = repository
        .save_stock(
            &ticket,
            StockStatus::Rejected,
            &action(ticket.id()),
            &[],
            Some(&entry),
        )
        .await
        .unwrap();
    let recorded: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM weighing.inbox WHERE event_id = $1)")
            .bind(entry.event_id)
            .fetch_one(&pool)
            .await
            .unwrap();

    assert!(!saved);
    assert!(recorded);
    assert_eq!(outbox_types(&pool).await.len(), before);
    assert_eq!(
        repository
            .find_by_id(company, ticket.id())
            .await
            .unwrap()
            .unwrap()
            .stock()
            .status,
        StockStatus::AwaitingLinks
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_transition_waiting_on_a_remove_finds_the_ticket_removed(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await;
    let mut ticket = registered(&pool, company, scale.id(), "1").await;
    let mut remover = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM weighing.tickets WHERE id = $1 FOR UPDATE")
        .bind(ticket.id())
        .execute(&mut *remover)
        .await
        .unwrap();
    let repository = tickets(&pool);
    let requested = {
        ticket.request_stock(&crate::enterprise::entities::ticket::tests::links(
            Some(Uuid::now_v7()),
            Some(Uuid::now_v7()),
        ));
        let ticket = ticket.clone();
        let repository = repository.clone();
        tokio::spawn(async move {
            repository
                .save_stock(
                    &ticket,
                    StockStatus::AwaitingLinks,
                    &action(ticket.id()),
                    &[],
                    None,
                )
                .await
        })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!requested.is_finished());
    sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = $1")
        .bind(ticket.id())
        .execute(&mut *remover)
        .await
        .unwrap();
    remover.commit().await.unwrap();

    let saved = requested.await.unwrap().unwrap();

    assert!(!saved);
    let status: String =
        sqlx::query_scalar("SELECT stock_status FROM weighing.ticket_stock WHERE ticket_id = $1")
            .bind(ticket.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(status, "awaiting_links");
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn remove_and_purge_refuse_tickets_in_the_stock_and_purge_deletes_the_children(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await;
    let mut ticket = registered(&pool, company, scale.id(), "1").await;
    let repository = tickets(&pool);
    sqlx::query("UPDATE weighing.ticket_stock SET stock_status = 'requested' WHERE ticket_id = $1")
        .bind(ticket.id())
        .execute(&pool)
        .await
        .unwrap();

    let removing = repository
        .remove(&ticket, &action(ticket.id()))
        .await
        .unwrap();
    let purging = repository
        .purge(&ticket, &action(ticket.id()))
        .await
        .unwrap();
    sqlx::query("UPDATE weighing.ticket_stock SET stock_status = 'rejected', stock_rejection = 'x' WHERE ticket_id = $1")
        .bind(ticket.id())
        .execute(&pool)
        .await
        .unwrap();
    ticket.apply(StockResult::Rejected("x".into()));
    ticket.remove().unwrap();
    let removed = repository
        .remove(&ticket, &action(ticket.id()))
        .await
        .unwrap();
    let removed_again = repository
        .remove(&ticket, &action(ticket.id()))
        .await
        .unwrap();
    let purged = repository
        .purge(&ticket, &action(ticket.id()))
        .await
        .unwrap();
    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM weighing.tickets) + (SELECT count(*) FROM weighing.ticket_products)
              + (SELECT count(*) FROM weighing.ticket_participants) + (SELECT count(*) FROM weighing.ticket_discounts)
              + (SELECT count(*) FROM weighing.ticket_stock)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(removing, Outcome::Refused(Refusal::TicketInStock));
    assert_eq!(purging, Outcome::Refused(Refusal::TicketInStock));
    assert_eq!(removed, Outcome::Done(()));
    assert_eq!(removed_again, Outcome::Refused(Refusal::TicketNotFound));
    assert_eq!(purged, Outcome::Done(()));
    assert_eq!(left, 0);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn alerts_each_scale_about_tickets_stuck_for_a_day_once_a_day(pool: PgPool) {
    let company = Uuid::now_v7();
    let scale = saved_scale(&pool, company).await;
    let old = registered(&pool, company, scale.id(), "1").await;
    registered(&pool, company, scale.id(), "2").await;
    sqlx::query(
        "UPDATE weighing.tickets SET created_at = now() - INTERVAL '25 hours' WHERE id = $1",
    )
    .bind(old.id())
    .execute(&pool)
    .await
    .unwrap();
    let job = AlertAwaitingTicketsUseCase::new(tickets(&pool));

    let first = job
        .handle(&Caller::system(None), AlertAwaitingTicketsRequest)
        .await
        .unwrap();
    let second = job
        .handle(&Caller::system(None), AlertAwaitingTicketsRequest)
        .await
        .unwrap();
    sqlx::query("UPDATE weighing.ticket_stock SET alerted_at = $2 WHERE ticket_id = $1")
        .bind(old.id())
        .bind(Utc::now() - chrono::Duration::hours(25))
        .execute(&pool)
        .await
        .unwrap();
    let next_day = job
        .handle(&Caller::system(None), AlertAwaitingTicketsRequest)
        .await
        .unwrap();

    assert_eq!((first.scales, first.tickets), (1, 1));
    assert_eq!((second.scales, second.tickets), (0, 0));
    assert_eq!((next_day.scales, next_day.tickets), (1, 1));
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox.events WHERE event_type = 'TicketsAwaitingStockDetected'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 2);
}
