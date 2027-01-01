use std::time::Duration;

use shared_kernel::Caller;
use shared_kernel::events::TicketStockRequested;
use sqlx::PgPool;
use uuid::Uuid;

use super::do_not_post_tests::job;
use crate::application::ports::note_supplies::NoteSupplies;
use crate::application::usecases::ticket::register::RegisterTicketRequest;
use crate::application::usecases::ticket::request_stock::RequestTicketStockRequest;
use crate::enterprise::entities::ticket::{NOTE_HAS_PURCHASE, Ticket};
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::infra::database::testing::{PgWorld, actions, open_months, published};

const NOTE: &str = "4820";

fn assert_held(ticket: &Ticket) {
    assert_eq!(ticket.stock().status(), StockStatus::Rejected);
    assert_eq!(ticket.stock().rejection(), Some(NOTE_HAS_PURCHASE));
}

fn another(pg: &PgWorld, external_id: &str) -> RegisterTicketRequest {
    let mut request = pg.request();
    request.external_id = external_id.to_string();
    request
}

/// An entry tied to a note with a purchase of supplies, and one without a note, both waiting for
/// their links, which are now made.
async fn tied_and_free(pg: &PgWorld) -> (Ticket, Uuid, Ticket) {
    let tied = pg.import(pg.request()).await;
    let free = pg.import(another(pg, "8000")).await;
    pg.link().await;
    let note = pg.supplies.tie(pg.company_id(), tied.id(), NOTE);
    (tied, note, free)
}

async fn run(pg: &PgWorld) -> usize {
    job(pg)
        .handle(&Caller::system(None), RequestTicketStockRequest)
        .await
        .unwrap()
        .failures
        .len()
}

async fn sent(pg: &PgWorld) -> Vec<Uuid> {
    published::<TicketStockRequested>(&pg.pool)
        .await
        .into_iter()
        .map(|event| event.ticket_id)
        .collect()
}

#[sqlx::test(migrations = false)]
async fn the_job_keeps_the_entry_of_a_note_with_a_purchase_out_and_sends_the_others(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let (tied, note, free) = tied_and_free(&pg).await;

    assert_eq!(run(&pg).await, 0);
    assert_eq!(run(&pg).await, 0);

    assert_held(&pg.stored(tied.id()).await);
    assert_eq!(
        pg.stored(free.id()).await.stock().status(),
        StockStatus::Requested
    );
    assert_eq!(sent(&pg).await, [free.id()]);
    let told = actions(&pool, "weighing.ticket.note_has_purchase").await;
    assert_eq!(told.len(), 1);
    assert_eq!(told[0]["entity_id"], tied.id().to_string());
    assert_eq!(told[0]["actor"]["kind"], "system");
    assert_eq!(told[0]["after"]["stock_rejection"], NOTE_HAS_PURCHASE);
    assert_eq!(told[0]["after"]["invoice_id"], note.to_string());
}

#[sqlx::test(migrations = false)]
async fn the_reposts_due_keep_it_out_once_and_send_the_others(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let (tied, _, free) = tied_and_free(&pg).await;
    sqlx::query(
        "UPDATE weighing.ticket_stock SET stock_status = 'rejected',
           stock_rejection = 'insufficient_stock', repost_due = true",
    )
    .execute(&pool)
    .await
    .unwrap();

    for _ in 0..2 {
        crate::infra::jobs::repost_due_tickets(
            pool.clone(),
            open_months(),
            pg.supplies.clone(),
            None,
        )
        .await
        .unwrap();
    }

    assert_held(&pg.stored(tied.id()).await);
    assert_eq!(sent(&pg).await, [free.id()]);
    assert_eq!(pg.supplies.asked().len(), 2);
}

#[sqlx::test(migrations = false)]
async fn while_the_notes_cannot_be_read_the_ticket_waits_and_then_goes(pool: PgPool) {
    let pg = PgWorld::new(pool).await;
    let ticket = pg.import(pg.request()).await;
    pg.link().await;

    pg.supplies.fail(true);
    let failures = run(&pg).await;
    let waiting = pg.stored(ticket.id()).await;
    let before = sent(&pg).await;
    pg.supplies.fail(false);
    let after = run(&pg).await;

    assert_eq!((failures, after), (1, 0));
    assert_eq!(waiting.stock().status(), StockStatus::AwaitingLinks);
    assert!(before.is_empty());
    assert_eq!(sent(&pg).await, [ticket.id()]);
}

#[sqlx::test(migrations = false)]
async fn neither_an_exit_nor_a_new_ticket_asks_about_notes(pool: PgPool) {
    let pg = PgWorld::new(pool).await;
    let exit = pg
        .import(RegisterTicketRequest {
            direction: "outbound".to_string(),
            ..pg.request()
        })
        .await;
    pg.link().await;

    run(&pg).await;
    let new = pg.import(another(&pg, "8000")).await;

    assert_eq!(new.stock().status(), StockStatus::Requested);
    assert_eq!(sent(&pg).await, [exit.id(), new.id()]);
    assert!(pg.supplies.asked().is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_scale_giving_a_product_to_a_skipped_ticket_saves_it_out_of_the_stock(pool: PgPool) {
    let pg = PgWorld::new(pool).await;
    pg.import(another(&pg, "8000")).await;
    pg.link().await;
    let skipped = pg
        .import(RegisterTicketRequest {
            product: None,
            ..pg.request()
        })
        .await;
    assert_eq!(skipped.stock().status(), StockStatus::Skipped);
    pg.supplies.tie(pg.company_id(), skipped.id(), NOTE);

    let answered = pg.import(pg.request()).await;

    assert_eq!(answered.id(), skipped.id());
    assert_held(&answered);
    let stored = pg.stored(skipped.id()).await;
    assert_held(&stored);
    assert!(stored.product().is_some());
    assert!(sent(&pg).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn an_entry_waits_for_who_ties_its_note_and_then_stays_out(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    pg.link().await;
    let mut tie = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(pg.supplies.lock_key(ticket.id()))
        .execute(&mut *tie)
        .await
        .unwrap();
    let tied = async {
        tokio::time::timeout(Duration::from_secs(30), async {
            while !sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS (SELECT 1 FROM pg_locks
                 WHERE locktype = 'advisory' AND NOT granted
                   AND database = (SELECT oid FROM pg_database
                                   WHERE datname = current_database()))",
            )
            .fetch_one(&pool)
            .await
            .unwrap()
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("the entry never waited for the ticket's lock");
        pg.supplies.tie(pg.company_id(), ticket.id(), NOTE);
        tie.commit().await.unwrap();
    };

    let (failures, ()) = tokio::join!(run(&pg), tied);

    assert_eq!(failures, 0);
    assert_held(&pg.stored(ticket.id()).await);
    assert!(sent(&pg).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_note_of_another_company_holds_nothing(pool: PgPool) {
    let pg = PgWorld::new(pool).await;
    let ticket = pg.import(pg.request()).await;
    pg.link().await;
    pg.supplies.tie(Uuid::now_v7(), ticket.id(), NOTE);

    run(&pg).await;

    assert_eq!(sent(&pg).await, [ticket.id()]);
}
