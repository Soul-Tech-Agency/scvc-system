use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Caller, RunFailures, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::ports::closed_months::ClosedMonths;
use crate::application::ports::note_supplies::NoteSupplies;
use crate::application::ports::ticket_link_directory::TicketLinkDirectory;

use crate::application::usecases::ticket::LastTried;
use crate::application::usecases::ticket::alert_awaiting::{
    AlertAwaitingTicketsRequest, AlertAwaitingTicketsUseCase,
};
use crate::application::usecases::ticket::dispatch_awaiting_alerts::{
    DispatchAwaitingAlertsRequest, DispatchAwaitingAlertsUseCase,
};
use crate::application::usecases::ticket::repost_due::{
    RepostDueTicketsRequest, RepostDueTicketsUseCase,
};
use crate::application::usecases::ticket::request_stock::{
    RequestTicketStockRequest, RequestTicketStockUseCase,
};
use crate::application::usecases::ticket::resolve_scale_changes::{
    ResolveScaleChangesRequest, ResolveScaleChangesUseCase,
};
use crate::application::usecases::ticket::resolve_scale_removals::{
    ResolveScaleRemovalsRequest, ResolveScaleRemovalsUseCase,
};
use crate::application::usecases::ticket::summarize_auto_reversals::{
    SummarizeAutoReversalsRequest, SummarizeAutoReversalsUseCase, days_to_summarize,
};
use crate::infra::alias_readers;
use crate::infra::database::scale_repository::PgScaleRepository;
use crate::infra::database::ticket_repository::PgTicketRepository;

/// The last of the scale's deletions and of its changes the job tried.
#[derive(Debug, Default)]
pub struct ScaleChangesCursor {
    pub(crate) removals: LastTried,
    pub(crate) changes: LastTried,
}

pub async fn resolve_scale_removals(
    pool: PgPool,
    links: Arc<dyn TicketLinkDirectory>,
    closed_months: Arc<dyn ClosedMonths>,
    note_supplies: Arc<dyn NoteSupplies>,
    request_id: Option<Uuid>,
    cursor: Arc<ScaleChangesCursor>,
) -> Result<usize, UseCaseError> {
    let tickets = Arc::new(PgTicketRepository::new(pool.clone()).with_note_supplies(note_supplies));
    let scales = Arc::new(PgScaleRepository::new(pool.clone()));
    let caller = Caller::system(request_id);
    let removals = ResolveScaleRemovalsUseCase::new(
        tickets.clone(),
        scales.clone(),
        alias_readers(&pool, closed_months.clone()),
        links.clone(),
    )
    .handle(
        &caller,
        ResolveScaleRemovalsRequest {
            last_tried: &cursor.removals,
        },
    )
    .await?;
    let changes = ResolveScaleChangesUseCase::new(
        tickets,
        scales,
        alias_readers(&pool, closed_months),
        links,
    )
    .handle(
        &caller,
        ResolveScaleChangesRequest {
            last_tried: &cursor.changes,
        },
    )
    .await?;
    Ok(removals.data.len() + changes.data.len())
}

pub async fn summarize_scale_auto_reversals(
    pool: PgPool,
    request_id: Option<Uuid>,
) -> Result<usize, UseCaseError> {
    let usecase = SummarizeAutoReversalsUseCase::new(Arc::new(PgTicketRepository::new(pool)));
    let mut sent = 0;
    let mut failures = Vec::new();
    for day in days_to_summarize(Utc::now()) {
        let response = usecase
            .handle(
                &Caller::system(request_id),
                SummarizeAutoReversalsRequest { day },
            )
            .await?;
        sent += response.data.len();
        failures.extend(response.failures);
    }
    RunFailures::check(failures)?;
    Ok(sent)
}

pub async fn request_ticket_stock(
    pool: PgPool,
    closed_months: Arc<dyn ClosedMonths>,
    note_supplies: Arc<dyn NoteSupplies>,
    request_id: Option<Uuid>,
) -> Result<usize, UseCaseError> {
    let usecase = RequestTicketStockUseCase::new(
        Arc::new(PgTicketRepository::new(pool.clone()).with_note_supplies(note_supplies)),
        alias_readers(&pool, closed_months),
    );
    let response = usecase
        .handle(&Caller::system(request_id), RequestTicketStockRequest)
        .await?;
    RunFailures::check(response.failures)?;
    Ok(response.data.len())
}

pub async fn repost_due_tickets(
    pool: PgPool,
    closed_months: Arc<dyn ClosedMonths>,
    note_supplies: Arc<dyn NoteSupplies>,
    request_id: Option<Uuid>,
) -> Result<usize, UseCaseError> {
    let usecase = RepostDueTicketsUseCase::new(
        Arc::new(PgTicketRepository::new(pool.clone()).with_note_supplies(note_supplies)),
        alias_readers(&pool, closed_months),
    );
    let response = usecase
        .handle(&Caller::system(request_id), RepostDueTicketsRequest)
        .await?;
    RunFailures::check(response.failures)?;
    Ok(response.data.len())
}

pub async fn alert_awaiting_tickets(
    pool: PgPool,
    request_id: Option<Uuid>,
) -> Result<usize, UseCaseError> {
    let usecase = AlertAwaitingTicketsUseCase::new(Arc::new(PgTicketRepository::new(pool)));
    let response = usecase
        .handle(&Caller::system(request_id), AlertAwaitingTicketsRequest)
        .await?;
    Ok(response.data.len())
}

pub async fn dispatch_awaiting_alerts(
    pool: PgPool,
    request_id: Option<Uuid>,
) -> Result<usize, UseCaseError> {
    let usecase = DispatchAwaitingAlertsUseCase::new(Arc::new(PgTicketRepository::new(pool)));
    let response = usecase
        .handle(&Caller::system(request_id), DispatchAwaitingAlertsRequest)
        .await?;
    RunFailures::check(response.failures)?;
    Ok(response.messages)
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::{
        TicketAwaitingLinkDetected, TicketStockRequested, TicketsAwaitingLinkSummarized,
        TicketsAwaitingStockDetected,
    };

    use shared_kernel::PageRequest;

    use super::*;
    use crate::application::repositories::traits::ticket_repository::{
        TicketFilter, TicketRepository,
    };
    use crate::application::usecases::fixtures::integration;
    use crate::application::usecases::ticket::register::RegisterTicketUseCase;
    use crate::enterprise::entities::ticket::Ticket;
    use crate::enterprise::value_objects::awaiting_alert::AwaitingAlertMode;
    use crate::enterprise::value_objects::scale_review::ScaleReview;
    use crate::enterprise::value_objects::stock_status::StockStatus;
    use crate::infra::database::testing::{PgWorld, actions, published};

    #[sqlx::test(migrations = false)]
    async fn the_stock_job_sends_tickets_whose_links_got_complete_oldest_first(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let later = pg.import(pg.request()).await;
        let mut request = pg.request();
        request.external_id = "8000".to_string();
        request.first_weighing_at = "2020-01-01T08:00:00-03:00".parse().unwrap();
        request.second_weighing_at = "2020-01-01T09:00:00-03:00".parse().unwrap();
        let older = pg.import(request).await;
        assert_eq!(later.stock().status(), StockStatus::AwaitingLinks);

        assert_eq!(
            request_ticket_stock(
                pool.clone(),
                crate::infra::database::testing::open_months(),
                crate::infra::database::testing::no_supplies(),
                None
            )
            .await
            .unwrap(),
            0
        );
        pg.link().await;
        let sent = request_ticket_stock(
            pool.clone(),
            crate::infra::database::testing::open_months(),
            crate::infra::database::testing::no_supplies(),
            Some(Uuid::now_v7()),
        )
        .await
        .unwrap();
        let again = request_ticket_stock(
            pool.clone(),
            crate::infra::database::testing::open_months(),
            crate::infra::database::testing::no_supplies(),
            None,
        )
        .await
        .unwrap();

        assert_eq!((sent, again), (2, 0));
        let requested = published::<TicketStockRequested>(&pool).await;
        assert_eq!(
            requested
                .iter()
                .map(|event| event.ticket_id)
                .collect::<Vec<_>>(),
            [older.id(), later.id()]
        );
        assert_eq!(requested[0].quantity_grams, 17_460_000);
        assert_eq!(requested[0].owner_id, Some(pg.world.magno));
        assert_eq!(
            actions(&pool, "weighing.ticket.request_stock").await.len(),
            2
        );
        assert_eq!(
            pg.stored(older.id()).await.stock().status(),
            StockStatus::Requested
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_rollout_job_reposts_each_flagged_ticket_once_as_the_system(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let later = pg.import(pg.request()).await;
        let mut request = pg.request();
        request.external_id = "8000".to_string();
        request.first_weighing_at = "2020-01-01T08:00:00-03:00".parse().unwrap();
        request.second_weighing_at = "2020-01-01T09:00:00-03:00".parse().unwrap();
        let older = pg.import(request).await;
        let mut request = pg.request();
        request.external_id = "8001".to_string();
        let removed = pg.import(request).await;
        pg.link().await;
        sqlx::query(
            "UPDATE weighing.ticket_stock SET stock_status = 'rejected',
               stock_rejection = 'insufficient_stock', repost_due = true
             WHERE ticket_id = ANY($1)",
        )
        .bind(vec![later.id(), older.id(), removed.id()])
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("UPDATE weighing.tickets SET deleted_at = now() WHERE id = $1")
            .bind(removed.id())
            .execute(&pool)
            .await
            .unwrap();

        let reposted = repost_due_tickets(
            pool.clone(),
            crate::infra::database::testing::open_months(),
            crate::infra::database::testing::no_supplies(),
            Some(Uuid::now_v7()),
        )
        .await
        .unwrap();
        let again = repost_due_tickets(
            pool.clone(),
            crate::infra::database::testing::open_months(),
            crate::infra::database::testing::no_supplies(),
            None,
        )
        .await
        .unwrap();

        assert_eq!((reposted, again), (2, 0));
        let requested = published::<TicketStockRequested>(&pool).await;
        assert_eq!(
            requested
                .iter()
                .map(|event| event.ticket_id)
                .collect::<Vec<_>>(),
            [older.id(), later.id()]
        );
        let actions = actions(&pool, "weighing.ticket.repost").await;
        assert_eq!(actions.len(), 2);
        assert!(
            actions
                .iter()
                .all(|action| action["actor"]["kind"] == "system"
                    && action["company_id"] == pg.company_id().to_string()
                    && action["after"]["cause"] == "negative_balance_rollout")
        );
        let flagged: i64 =
            sqlx::query_scalar("SELECT count(*) FROM weighing.ticket_stock WHERE repost_due")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(flagged, 0);
        assert_eq!(
            pg.stored(removed.id()).await.stock().status(),
            StockStatus::Rejected
        );
        assert_eq!(
            pg.stored(older.id()).await.stock().status(),
            StockStatus::Requested
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_tickets_of_a_reopened_month_are_reposted_and_the_others_keep_waiting(
        pool: PgPool,
    ) {
        let pg = PgWorld::new(pool.clone()).await;
        let mut tickets = Vec::new();
        for (external_id, weighed_at) in [
            ("8000", "2020-01-31T23:59:59-03:00"),
            ("8001", "2020-02-01T00:00:00-03:00"),
            ("8002", "2020-02-29T23:59:59-03:00"),
            ("8003", "2020-02-10T09:00:00-03:00"),
        ] {
            let mut request = pg.request();
            request.external_id = external_id.to_string();
            request.second_weighing_at = weighed_at.parse().unwrap();
            request.first_weighing_at = request.second_weighing_at - chrono::Duration::hours(1);
            tickets.push(pg.import(request).await);
        }
        pg.link().await;
        let ids: Vec<Uuid> = tickets.iter().map(Ticket::id).collect();
        sqlx::query(
            "UPDATE weighing.ticket_stock SET stock_status = 'rejected',
               stock_rejection = CASE WHEN ticket_id = $2 THEN 'insufficient_stock'
                 ELSE 'period_closed' END
             WHERE ticket_id = ANY($1)",
        )
        .bind(&ids)
        .bind(ids[3])
        .execute(&pool)
        .await
        .unwrap();
        let january = "2020-01-01".parse().unwrap();
        let february = "2020-02-01".parse().unwrap();
        assert_eq!(
            pg.tickets().months_awaited().await.unwrap(),
            [(pg.company_id(), january), (pg.company_id(), february)]
        );
        let summary = pg
            .tickets()
            .scale_review_summary(pg.company_id(), &[])
            .await
            .unwrap();
        assert_eq!(summary.months_closed, 3);
        let listed = pg
            .tickets()
            .list(
                pg.company_id(),
                &TicketFilter {
                    scale_review: Some(ScaleReview::MonthClosed),
                    ..TicketFilter::default()
                },
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(listed.total, 3);
        sqlx::query(
            "UPDATE weighing.tickets SET first_weighing_at = '2020-02-15T12:00:00Z',
                    second_weighing_at = '2020-02-15T12:00:00Z'
             WHERE id = ANY($1)",
        )
        .bind(&ids[1..3])
        .execute(&pool)
        .await
        .unwrap();
        let mut paged = Vec::new();
        let mut after = None;
        for _ in 0..3 {
            let page = pg
                .tickets()
                .awaiting_months(
                    &[(pg.company_id(), january), (pg.company_id(), february)],
                    after.as_ref(),
                    1,
                )
                .await
                .unwrap();
            paged.extend(page.iter().map(|key| key.id));
            after = page.last().copied();
        }
        let mut same_instant = ids[1..3].to_vec();
        same_instant.sort();
        assert_eq!(paged, [ids[0], same_instant[0], same_instant[1]]);
        assert!(
            pg.tickets()
                .awaiting_months(&[(pg.company_id(), february)], after.as_ref(), 1)
                .await
                .unwrap()
                .is_empty()
        );
        let months = crate::infra::database::testing::open_months();
        months.close(pg.company_id(), january);
        months.close(pg.company_id(), february);

        let while_closed = repost_due_tickets(
            pool.clone(),
            months.clone(),
            crate::infra::database::testing::no_supplies(),
            None,
        )
        .await
        .unwrap();
        months.reopen(pg.company_id(), february);
        let reposted = repost_due_tickets(
            pool.clone(),
            months.clone(),
            crate::infra::database::testing::no_supplies(),
            None,
        )
        .await
        .unwrap();
        let again = repost_due_tickets(
            pool.clone(),
            months,
            crate::infra::database::testing::no_supplies(),
            None,
        )
        .await
        .unwrap();

        assert_eq!((while_closed, reposted, again), (0, 2, 0));
        for (id, status) in ids.iter().zip([
            StockStatus::Rejected,
            StockStatus::Requested,
            StockStatus::Requested,
            StockStatus::Rejected,
        ]) {
            assert_eq!(pg.stored(*id).await.stock().status(), status);
        }
    }

    async fn refuse_updates_of(pool: &PgPool, ticket_id: Uuid) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE FUNCTION public.refuse() RETURNS trigger LANGUAGE plpgsql AS
               $$ BEGIN RAISE EXCEPTION 'refused by the test'; END $$;
             CREATE TRIGGER refuse BEFORE UPDATE ON weighing.ticket_stock FOR EACH ROW
               WHEN (OLD.ticket_id = '{ticket_id}') EXECUTE FUNCTION public.refuse();"
        )))
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn the_stock_job_that_leaves_a_ticket_behind_ends_as_failed_after_sending_the_others(
        pool: PgPool,
    ) {
        let pg = PgWorld::new(pool.clone()).await;
        let mut ids = Vec::new();
        for external_id in ["8000", "8001"] {
            let mut request = pg.request();
            request.external_id = external_id.to_string();
            ids.push(pg.import(request).await.id());
        }
        pg.link().await;
        ids.sort();
        refuse_updates_of(&pool, ids[0]).await;
        let months = crate::infra::database::testing::open_months();

        let failed = request_ticket_stock(
            pool.clone(),
            months,
            crate::infra::database::testing::no_supplies(),
            None,
        )
        .await
        .unwrap_err();

        let debug = format!("{failed:?}");
        assert!(debug.contains("RunFailures"), "{debug}");
        for (id, status) in ids
            .iter()
            .zip([StockStatus::AwaitingLinks, StockStatus::Requested])
        {
            assert_eq!(pg.stored(*id).await.stock().status(), status);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_run_that_leaves_a_ticket_behind_ends_as_failed_after_reposting_the_others(
        pool: PgPool,
    ) {
        let pg = PgWorld::new(pool.clone()).await;
        let mut ids = Vec::new();
        for external_id in ["8000", "8001"] {
            let mut request = pg.request();
            request.external_id = external_id.to_string();
            ids.push(pg.import(request).await.id());
        }
        pg.link().await;
        sqlx::query(
            "UPDATE weighing.ticket_stock SET stock_status = 'rejected',
               stock_rejection = 'period_closed'
             WHERE ticket_id = ANY($1)",
        )
        .bind(&ids)
        .execute(&pool)
        .await
        .unwrap();
        ids.sort();
        refuse_updates_of(&pool, ids[0]).await;
        let months = crate::infra::database::testing::open_months();

        let failed = repost_due_tickets(
            pool.clone(),
            months,
            crate::infra::database::testing::no_supplies(),
            None,
        )
        .await
        .unwrap_err();

        let debug = format!("{failed:?}");
        assert!(debug.contains("RunFailures"), "{debug}");
        assert!(debug.contains("refused by the test"), "{debug}");
        for (id, status) in ids
            .iter()
            .zip([StockStatus::Rejected, StockStatus::Requested])
        {
            assert_eq!(pg.stored(*id).await.stock().status(), status);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_alert_job_warns_once_per_scale_for_tickets_stuck_a_day(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let stuck = pg.import(pg.request()).await;
        let mut request = pg.request();
        request.external_id = "9002".to_string();
        let fresh = pg.import(request).await;
        let mut request = pg.request();
        request.external_id = "9003".to_string();
        request.third_party = true;
        let avulsa = pg.import(request).await;
        sqlx::query(
            "UPDATE weighing.tickets SET created_at = now() - interval '30 hours'
             WHERE id = ANY($1)",
        )
        .bind(vec![stuck.id(), avulsa.id()])
        .execute(&pool)
        .await
        .unwrap();

        let alerted = alert_awaiting_tickets(pool.clone(), None).await.unwrap();
        let again = alert_awaiting_tickets(pool.clone(), None).await.unwrap();

        assert_eq!((alerted, again), (1, 0));
        let alerts = published::<TicketsAwaitingStockDetected>(&pool).await;
        assert_eq!(
            alerts,
            [TicketsAwaitingStockDetected {
                company_id: pg.company_id(),
                scale_id: pg.world.scale.id(),
                scale_name: "Balança da matriz".to_string(),
                responsible_user_id: pg.world.scale.responsible_user_id(),
                ticket_count: 1,
            }]
        );
        assert!(pg.stored(stuck.id()).await.stock().alerted_at().is_some());
        assert!(pg.stored(fresh.id()).await.stock().alerted_at().is_none());
        assert!(pg.stored(avulsa.id()).await.stock().alerted_at().is_none());
        assert_eq!(
            actions(&pool, "weighing.ticket.alert_awaiting").await.len(),
            1
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_backlog_beyond_a_batch_weighed_at_the_same_time_is_sent_once_each(pool: PgPool) {
        let pg = std::sync::Arc::new(PgWorld::new(pool.clone()).await);
        let connections = std::sync::Arc::new(tokio::sync::Semaphore::new(4));
        let imports: Vec<_> = (0..130)
            .map(|index| {
                let pg = pg.clone();
                let connections = connections.clone();
                tokio::spawn(async move {
                    let _connection = connections.acquire_owned().await.unwrap();
                    let mut request = pg.request();
                    request.external_id = format!("{}", 7000 + index);
                    pg.import(request).await;
                })
            })
            .collect();
        for import in imports {
            import.await.unwrap();
        }
        pg.link().await;

        let sent = request_ticket_stock(
            pool.clone(),
            crate::infra::database::testing::open_months(),
            crate::infra::database::testing::no_supplies(),
            None,
        )
        .await
        .unwrap();
        let again = request_ticket_stock(
            pool.clone(),
            crate::infra::database::testing::open_months(),
            crate::infra::database::testing::no_supplies(),
            None,
        )
        .await
        .unwrap();

        assert_eq!((sent, again), (130, 0));
        let requested = published::<TicketStockRequested>(&pool).await;
        let mut ids: Vec<_> = requested.iter().map(|event| event.ticket_id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!((requested.len(), ids.len()), (130, 130));
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM weighing.ticket_stock WHERE stock_status <> 'requested'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(waiting, 0);
        assert_eq!(
            actions(&pool, "weighing.ticket.request_stock").await.len(),
            130
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_alert_job_ignores_what_left_the_waiting_and_warns_again_after_a_day(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let waiting = pg.import(pg.request()).await;
        let mut request = pg.request();
        request.external_id = "9002".to_string();
        let linked = pg.import(request).await;
        sqlx::query("UPDATE weighing.tickets SET created_at = now() - interval '30 hours'")
            .execute(&pool)
            .await
            .unwrap();
        pg.link().await;
        sqlx::query(
            "UPDATE weighing.ticket_stock SET stock_status = 'rejected',
                    stock_rejection = 'insufficient_stock' WHERE ticket_id = $1",
        )
        .bind(linked.id())
        .execute(&pool)
        .await
        .unwrap();

        let first = alert_awaiting_tickets(pool.clone(), None).await.unwrap();
        sqlx::query(
            "UPDATE weighing.ticket_stock SET alerted_at = now() - interval '23 hours'
             WHERE ticket_id = $1",
        )
        .bind(waiting.id())
        .execute(&pool)
        .await
        .unwrap();
        let too_soon = alert_awaiting_tickets(pool.clone(), None).await.unwrap();
        sqlx::query(
            "UPDATE weighing.ticket_stock SET alerted_at = now() - interval '25 hours'
             WHERE ticket_id = $1",
        )
        .bind(waiting.id())
        .execute(&pool)
        .await
        .unwrap();
        let next_day = alert_awaiting_tickets(pool.clone(), None).await.unwrap();

        assert_eq!((first, too_soon, next_day), (1, 0, 1));
        let alerts = published::<TicketsAwaitingStockDetected>(&pool).await;
        assert_eq!(alerts.len(), 2);
        assert!(alerts.iter().all(|alert| alert.ticket_count == 1));
        assert!(pg.stored(linked.id()).await.stock().alerted_at().is_none());
    }
    async fn immediate(pg: &PgWorld, number: usize, catch_up: Option<&str>) -> Ticket {
        let mut request = pg.request();
        request.external_id = format!("{number}");
        request.catch_up_id = catch_up.map(str::to_string);
        RegisterTicketUseCase::new(pg.tickets(), pg.sources())
            .with_alert_mode(AwaitingAlertMode::Immediate)
            .with_clock(std::sync::Arc::new(|| {
                "2026-10-30T10:00:00-03:00".parse().unwrap()
            }))
            .handle(&integration(pg.company_id(), &["ticket:create"]), request)
            .await
            .unwrap()
            .data
    }

    #[sqlx::test(migrations = false)]
    async fn a_day_arrival_is_announced_in_the_import_transaction_and_a_catch_up_one_is_held(
        pool: PgPool,
    ) {
        let pg = PgWorld::new(pool.clone()).await;

        let single = immediate(&pg, 1, None).await;
        let held = immediate(&pg, 2, Some("ep-1")).await;

        let events = published::<TicketAwaitingLinkDetected>(&pool).await;
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].ticket_id, single.id());
        assert_eq!(events[0].producer_name.as_deref(), Some("Magno"));
        let rows: Vec<(Uuid, String, String, Option<String>, bool)> = sqlx::query_as(
            "SELECT ticket_id, status, reason, catch_up_id, due_at IS NULL
             FROM weighing.ticket_alerts ORDER BY created_at, ticket_id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(rows.len(), 2);
        let held_row = rows.iter().find(|row| row.0 == held.id()).unwrap();
        assert_eq!(
            (
                held_row.1.as_str(),
                held_row.2.as_str(),
                held_row.3.as_deref(),
                held_row.4
            ),
            ("held", "catch_up", Some("ep-1"), false)
        );
        let sensitive: bool = sqlx::query_scalar(
            "SELECT sensitive FROM outbox.events WHERE event_type = 'TicketAwaitingLinkDetected'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(sensitive);
    }

    #[sqlx::test(migrations = false)]
    async fn the_dispatch_job_drops_tickets_linked_before_the_release_and_sends_nothing(
        pool: PgPool,
    ) {
        let pg = PgWorld::new(pool.clone()).await;
        let first = immediate(&pg, 1, Some("ep-1")).await;
        let second = immediate(&pg, 2, Some("ep-1")).await;
        let linked = immediate(&pg, 3, Some("ep-1")).await;
        pg.link().await;
        sqlx::query("UPDATE weighing.ticket_stock SET stock_status = 'rejected', stock_rejection = 'insufficient_stock' WHERE ticket_id = $1")
            .bind(linked.id())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE weighing.ticket_alerts SET due_at = now() - interval '1 minute'")
            .execute(&pool)
            .await
            .unwrap();

        let (left, right) = tokio::join!(
            dispatch_awaiting_alerts(pool.clone(), None),
            dispatch_awaiting_alerts(pool.clone(), None)
        );
        let again = dispatch_awaiting_alerts(pool.clone(), None).await.unwrap();

        let _ = (first, second);
        assert_eq!(left.unwrap() + right.unwrap(), 0);
        assert_eq!(again, 0);
        let summaries = published::<TicketsAwaitingLinkSummarized>(&pool).await;
        assert!(summaries.is_empty());
        let statuses: Vec<String> =
            sqlx::query_scalar("SELECT status FROM weighing.ticket_alerts ORDER BY status")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(statuses, ["dropped", "dropped", "dropped"]);
    }

    #[sqlx::test(migrations = false)]
    async fn the_dispatch_job_summarizes_a_due_batch_exactly_once_under_concurrency(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        for number in 1..=4 {
            let mut request = pg.request();
            request.external_id = format!("{number}");
            request.catch_up_id = Some("ep-1".to_string());
            RegisterTicketUseCase::new(pg.tickets(), pg.sources())
                .with_alert_mode(AwaitingAlertMode::Immediate)
                .handle(&integration(pg.company_id(), &["ticket:create"]), request)
                .await
                .unwrap();
        }
        sqlx::query("UPDATE weighing.ticket_alerts SET due_at = now() - interval '1 minute'")
            .execute(&pool)
            .await
            .unwrap();
        let hour: i32 = sqlx::query_scalar(
            "SELECT extract(hour FROM now() AT TIME ZONE 'America/Sao_Paulo')::int",
        )
        .fetch_one(&pool)
        .await
        .unwrap();

        let (left, right) = tokio::join!(
            dispatch_awaiting_alerts(pool.clone(), None),
            dispatch_awaiting_alerts(pool.clone(), None)
        );

        let sent = left.unwrap() + right.unwrap();
        let summaries = published::<TicketsAwaitingLinkSummarized>(&pool).await;
        if (6..22).contains(&hour) {
            assert_eq!(sent, 1);
            assert_eq!(summaries.len(), 1);
            assert_eq!(summaries[0].ticket_count, 4);
            assert_eq!(summaries[0].producer_code_count, 1);
            assert_eq!(
                actions(&pool, "weighing.ticket_alert.dispatch").await.len(),
                1
            );
        } else {
            assert_eq!(sent, 0);
            let held: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM weighing.ticket_alerts WHERE status = 'held'",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(held, 4);
        }
    }
}
