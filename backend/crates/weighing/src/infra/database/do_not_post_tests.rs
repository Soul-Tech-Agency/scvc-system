use std::time::Duration;

use shared_kernel::events::{TicketStockRequested, TicketStockReversalRequested};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Caller, RepositoryError, UseCaseError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::application::usecases::fixtures::{nothing_linked, owner};
use crate::application::usecases::ticket::register_manual::{
    RegisterManualTicketRequest, RegisterManualTicketUseCase,
};
use crate::application::usecases::ticket::request_stock::{
    RequestTicketStockRequest, RequestTicketStockUseCase,
};
use crate::application::usecases::ticket::revert::{
    RevertTicketRequest, RevertTicketResponse, RevertTicketUseCase,
};
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::infra::database::testing::{PgWorld, action, published};

const DO_NOT_POST_VERSION: i64 = 20270106120000;

/// Marks as the route of a later release will: the ticket's row, by its version.
pub(super) async fn mark(
    conn: &mut PgConnection,
    ticket: &Ticket,
    covered_by: &str,
    covered_by_id: Uuid,
) -> bool {
    let updated = sqlx::query(
        "UPDATE weighing.tickets SET version = version + 1 WHERE id = $1 AND version = $2",
    )
    .bind(ticket.id())
    .bind(ticket.version())
    .execute(&mut *conn)
    .await
    .unwrap();
    if updated.rows_affected() == 0 {
        return false;
    }
    sqlx::query(
        "UPDATE weighing.ticket_stock
         SET stock_status = 'skipped', stock_movement_id = NULL, stock_rejection = NULL,
             not_posted_at = now(), not_posted_by_user_id = $2,
             not_posted_reason = 'Venda digitada', covered_by = $3, covered_by_id = $4
         WHERE ticket_id = $1",
    )
    .bind(ticket.id())
    .bind(Uuid::now_v7())
    .bind(covered_by)
    .bind(covered_by_id)
    .execute(conn)
    .await
    .unwrap();
    true
}

pub(super) async fn waiting_with_links(pg: &PgWorld) -> Ticket {
    let ticket = pg.import(pg.request()).await;
    pg.link().await;
    assert_eq!(ticket.stock().status(), StockStatus::AwaitingLinks);
    pg.stored(ticket.id()).await
}

pub(super) fn job(pg: &PgWorld) -> RequestTicketStockUseCase {
    RequestTicketStockUseCase::new(pg.tickets(), pg.sources().aliases)
}

pub(super) async fn posted_manual_exit(pg: &PgWorld) -> Ticket {
    let ticket = RegisterManualTicketUseCase::new(pg.tickets(), pg.sources())
        .before_the_approval()
        .handle(
            &owner(pg.company_id()),
            RegisterManualTicketRequest {
                retry: None,
                direction: "outbound".to_string(),
                product_id: pg.world.soybean,
                partners: vec![(PartnerType::Customer, pg.world.joao)],
                own_stock: true,
                gross_weight_kg: 45_000,
                tare_weight_kg: 15_000,
                discounts: Vec::new(),
                first_weighing_at: None,
                second_weighing_at: "2026-10-13T09:20:00-03:00".parse().unwrap(),
                tractor_plate: Some("ABC1D23".to_string()),
                trailer_plates: Vec::new(),
                harvest_id: None,
                reason: Some("paper_ticket".to_string()),
                reason_text: None,
                source_document: None,
                weight_confirmed: false,
            },
        )
        .await
        .unwrap()
        .data;
    let mut posted = pg.stored(ticket.id()).await;
    assert!(posted.record_posted(Uuid::now_v7(), None));
    pg.tickets()
        .save(&posted, &action(posted.id()), &[])
        .await
        .unwrap();
    pg.stored(ticket.id()).await
}

async fn revert(pg: &PgWorld, exit: Uuid) -> Result<RevertTicketResponse, UseCaseError> {
    RevertTicketUseCase::new(pg.tickets(), pg.sources(), nothing_linked())
        .handle(
            &owner(pg.company_id()),
            RevertTicketRequest {
                id: exit,
                reason: "Peso errado".to_string(),
            },
        )
        .await
}

fn covers<T>(result: &Result<T, UseCaseError>) -> bool {
    matches!(
        result,
        Err(UseCaseError::Detailed(refusal)) if refusal.code == "exit_covers_ticket"
    )
}

#[sqlx::test(migrations = false)]
async fn the_columns_are_additive_mark_no_ticket_and_the_down_drops_them(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    let stock = || async {
        sqlx::query_scalar::<_, String>(
            "SELECT (to_jsonb(k) - 'not_posted_at' - 'not_posted_by_user_id'
                     - 'not_posted_reason' - 'covered_by' - 'covered_by_id'
                     - 'covered_quantity_grams' - 'posted_anyway_for'
                     - 'ever_posted' - 'stock_rejection_title_id' - 'without_harvest' - 'residue_movement_id' - 'residue_product_id'
                         - 'residue_grams' - 'residue_skipped')::text
             FROM weighing.ticket_stock k ORDER BY ticket_id",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    let objects = || async {
        sqlx::query_as::<_, (i64, i64)>(
            "SELECT (SELECT count(*) FROM information_schema.columns
                     WHERE table_schema = 'weighing' AND table_name = 'ticket_stock'
                       AND (column_name LIKE 'not_posted%' OR column_name LIKE 'covered_%'
                            OR column_name = 'posted_anyway_for')),
                    (SELECT count(*) FROM pg_indexes
                     WHERE schemaname = 'weighing' AND indexname = 'ticket_stock_covered_by_idx')",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let before = stock().await;
    assert_eq!(before.len(), 1);

    sqlx::migrate!()
        .undo(&pool, DO_NOT_POST_VERSION - 1)
        .await
        .unwrap();
    assert_eq!(objects().await, (0, 0));
    assert_eq!(stock().await, before);

    crate::migrate(&pool).await.unwrap();
    assert_eq!(objects().await, (7, 1));
    assert_eq!(stock().await, before);
    let marked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM weighing.ticket_stock WHERE not_posted_at IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(marked, 0);
    assert_eq!(
        pg.stored(ticket.id()).await.stock().status(),
        StockStatus::AwaitingLinks
    );
}

#[sqlx::test(migrations = false)]
async fn a_mark_is_whole_and_only_on_a_ticket_out_of_the_stock(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = pg.import(pg.request()).await;
    let mut conn = pool.acquire().await.unwrap();
    assert!(mark(&mut conn, &ticket, "movement", Uuid::now_v7()).await);

    sqlx::query("UPDATE weighing.ticket_stock SET not_posted_reason = repeat('a', 10000)")
        .execute(&mut *conn)
        .await
        .unwrap();
    for (change, constraint) in [
        (
            "UPDATE weighing.ticket_stock SET not_posted_reason = repeat('a', 10001)",
            "ticket_stock_not_posted_reason_check",
        ),
        (
            "UPDATE weighing.ticket_stock SET covered_by_id = NULL",
            "ticket_stock_not_posted_check",
        ),
        (
            "UPDATE weighing.ticket_stock SET not_posted_reason = 'ab'",
            "ticket_stock_not_posted_reason_check",
        ),
        (
            "UPDATE weighing.ticket_stock SET covered_by = 'transfer'",
            "ticket_stock_covered_by_check",
        ),
        (
            "UPDATE weighing.ticket_stock SET covered_by_id = ticket_id",
            "ticket_stock_covered_by_itself_check",
        ),
        (
            "UPDATE weighing.ticket_stock SET stock_status = 'requested'",
            "ticket_stock_not_posted_status_check",
        ),
        (
            "UPDATE weighing.ticket_stock SET covered_quantity_grams = 0",
            "ticket_stock_covered_quantity_check",
        ),
        (
            "UPDATE weighing.ticket_stock SET posted_anyway_for = ''",
            "ticket_stock_posted_anyway_for_check",
        ),
    ] {
        let error = sqlx::query(change).execute(&mut *conn).await.unwrap_err();
        assert_eq!(
            error.as_database_error().unwrap().constraint(),
            Some(constraint)
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_details_of_a_mark_are_read_and_no_save_changes_them(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = waiting_with_links(&pg).await;
    let mut conn = pool.acquire().await.unwrap();
    assert!(mark(&mut conn, &ticket, "movement", Uuid::now_v7()).await);
    sqlx::query(
        "UPDATE weighing.ticket_stock
         SET covered_quantity_grams = 29500000, posted_anyway_for = 'compared'",
    )
    .execute(&pool)
    .await
    .unwrap();

    let read = pg.stored(ticket.id()).await;
    let expected = read.stock().clone();
    let mark = expected.mark().unwrap();
    assert_eq!(mark.covered_quantity_grams, Some(29_500_000));
    assert_eq!(mark.reason, "Venda digitada");
    assert_eq!(expected.posted_anyway_for(), Some("compared"));
    pg.tickets()
        .save(&read, &action(read.id()), &[])
        .await
        .unwrap();

    assert_eq!(pg.stored(ticket.id()).await.stock(), &expected);
}

#[sqlx::test(migrations = false)]
async fn a_marked_ticket_is_read_kept_and_never_sent(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = waiting_with_links(&pg).await;
    let mut conn = pool.acquire().await.unwrap();
    assert!(mark(&mut conn, &ticket, "movement", Uuid::now_v7()).await);

    job(&pg)
        .handle(&Caller::system(None), RequestTicketStockRequest)
        .await
        .unwrap();
    let mut marked = pg.stored(ticket.id()).await;
    let links = crate::enterprise::entities::ticket::TicketLinks::default();
    assert_eq!(marked.restock(&links), None);
    assert_eq!(marked.stock().status(), StockStatus::Skipped);
    pg.tickets()
        .save(&marked, &action(marked.id()), &[])
        .await
        .unwrap();

    let kept: bool = sqlx::query_scalar(
        "SELECT stock_status = 'skipped' AND not_posted_at IS NOT NULL
                AND covered_by_id IS NOT NULL
         FROM weighing.ticket_stock WHERE ticket_id = $1",
    )
    .bind(ticket.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(kept);
    assert!(published::<TicketStockRequested>(&pool).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn marking_and_posting_the_same_ticket_at_once_saves_only_the_mark(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = waiting_with_links(&pg).await;
    let mut marking = pool.begin().await.unwrap();
    assert!(mark(&mut marking, &ticket, "movement", Uuid::now_v7()).await);

    let posting_job = job(&pg);
    let mut posting = tokio::spawn(async move {
        posting_job
            .handle(&Caller::system(None), RequestTicketStockRequest)
            .await
    });
    let waits = tokio::time::timeout(Duration::from_millis(500), &mut posting).await;
    assert!(
        waits.is_err(),
        "the post waits for the lock of the ticket's row"
    );
    marking.commit().await.unwrap();

    assert!(posting.await.unwrap().unwrap().data.is_empty());
    assert_eq!(
        pg.stored(ticket.id()).await.stock().status(),
        StockStatus::Skipped
    );
    assert!(published::<TicketStockRequested>(&pool).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_mark_decided_before_the_ticket_was_posted_changes_nothing(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let ticket = waiting_with_links(&pg).await;
    job(&pg)
        .handle(&Caller::system(None), RequestTicketStockRequest)
        .await
        .unwrap();

    let mut conn = pool.acquire().await.unwrap();
    assert!(!mark(&mut conn, &ticket, "movement", Uuid::now_v7()).await);

    assert_eq!(
        pg.stored(ticket.id()).await.stock().status(),
        StockStatus::Requested
    );
    assert_eq!(published::<TicketStockRequested>(&pool).await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn marking_and_reverting_the_manual_exit_at_once_saves_only_the_mark(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let exit = posted_manual_exit(&pg).await;
    let ticket = waiting_with_links(&pg).await;
    let mut marking = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM weighing.tickets WHERE id = $1 FOR UPDATE")
        .bind(exit.id())
        .execute(&mut *marking)
        .await
        .unwrap();
    assert!(mark(&mut marking, &ticket, "manual_ticket", exit.id()).await);

    let usecase = RevertTicketUseCase::new(pg.tickets(), pg.sources(), nothing_linked());
    let (actor, id) = (owner(pg.company_id()), exit.id());
    let mut reverting = tokio::spawn(async move {
        usecase
            .handle(
                &actor,
                RevertTicketRequest {
                    id,
                    reason: "Peso errado".to_string(),
                },
            )
            .await
    });
    let waits = tokio::time::timeout(Duration::from_millis(500), &mut reverting).await;
    assert!(
        waits.is_err(),
        "the revert waits for the lock of the exit's row"
    );
    marking.commit().await.unwrap();

    let refused = reverting.await.unwrap();
    assert!(
        covers(&refused)
            || matches!(
                refused,
                Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
            )
    );
    assert_eq!(pg.stored(exit.id()).await, exit);
    assert!(
        published::<TicketStockReversalRequested>(&pool)
            .await
            .is_empty()
    );
    assert!(covers(&revert(&pg, exit.id()).await));
}

#[sqlx::test(migrations = false)]
async fn an_exit_is_free_without_a_mark_of_its_company_on_a_ticket_not_removed(pool: PgPool) {
    let pg = PgWorld::new(pool.clone()).await;
    let exit = posted_manual_exit(&pg).await;
    let ticket = waiting_with_links(&pg).await;
    let mut conn = pool.acquire().await.unwrap();
    assert!(mark(&mut conn, &ticket, "manual_ticket", exit.id()).await);
    let tickets = pg.tickets();
    assert_eq!(
        tickets
            .covered_ticket(pg.company_id(), exit.id())
            .await
            .unwrap(),
        Some((ticket.id(), ticket.scale_code().to_string()))
    );
    assert_eq!(
        tickets
            .covered_ticket(Uuid::now_v7(), exit.id())
            .await
            .unwrap(),
        None
    );

    sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = $1")
        .bind(ticket.id())
        .execute(&pool)
        .await
        .unwrap();

    let reverted = revert(&pg, exit.id()).await.unwrap().data;
    assert_eq!(reverted.stock().status(), StockStatus::ReversalRequested);
}
