use std::sync::Arc;

use shared_kernel::{Caller, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::usecases::ticket::alert_awaiting::{
    AlertAwaitingTicketsRequest, AlertAwaitingTicketsUseCase,
};
use crate::application::usecases::ticket::request_stock::{
    RequestTicketStockRequest, RequestTicketStockUseCase,
};
use crate::infra::alias_readers;
use crate::infra::database::ticket_repository::PgTicketRepository;

pub async fn request_ticket_stock(
    pool: PgPool,
    request_id: Option<Uuid>,
) -> Result<usize, UseCaseError> {
    let usecase = RequestTicketStockUseCase::new(
        Arc::new(PgTicketRepository::new(pool.clone())),
        alias_readers(&pool),
    );
    let response = usecase
        .handle(&Caller::system(request_id), RequestTicketStockRequest)
        .await?;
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

#[cfg(test)]
mod tests {
    use shared_kernel::events::{TicketStockRequested, TicketsAwaitingStockDetected};

    use super::*;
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

        assert_eq!(request_ticket_stock(pool.clone(), None).await.unwrap(), 0);
        pg.link().await;
        let sent = request_ticket_stock(pool.clone(), Some(Uuid::now_v7()))
            .await
            .unwrap();
        let again = request_ticket_stock(pool.clone(), None).await.unwrap();

        assert_eq!((sent, again), (2, 0));
        let requested = published::<TicketStockRequested>(&pool).await;
        assert_eq!(
            requested
                .iter()
                .map(|event| event.ticket_id)
                .collect::<Vec<_>>(),
            [older.id(), later.id()]
        );
        assert_eq!(requested[0].quantity_grams, 18_000_000);
        assert_eq!(requested[0].owner_id, Some(pg.world.marco));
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
        let imports: Vec<_> = (0..130)
            .map(|index| {
                let pg = pg.clone();
                tokio::spawn(async move {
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

        let sent = request_ticket_stock(pool.clone(), None).await.unwrap();
        let again = request_ticket_stock(pool.clone(), None).await.unwrap();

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
}
