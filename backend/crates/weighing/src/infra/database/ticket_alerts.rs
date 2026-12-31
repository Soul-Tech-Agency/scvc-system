use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{MissingProducer, MissingProduct};
use shared_kernel::{RepositoryError, outbox};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::application::repositories::traits::ticket_repository::{
    AlertBatch, AlertRequest, AlertSettlement, DueAlert, DueScale,
};
use crate::enterprise::value_objects::awaiting_alert::{
    AlertContext, AlertReason, AlertStatus, Placement, catch_up_due, catch_up_summary_gap_start,
    ceiling_window_start, place,
};

/// One at a time per scale: two runs at once would each take part of the due rows and send two summaries.
async fn hold_scale(conn: &mut PgConnection, scale_id: Uuid) -> Result<(), RepositoryError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind(scale_id.to_string())
        .execute(conn)
        .await?;
    Ok(())
}

pub async fn record(conn: &mut PgConnection, alert: &AlertRequest) -> Result<(), RepositoryError> {
    hold_scale(conn, alert.scale_id).await?;
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM weighing.ticket_alerts WHERE ticket_id = $1)",
    )
    .bind(alert.ticket_id)
    .fetch_one(&mut *conn)
    .await?;
    if exists {
        return Ok(());
    }
    let immediate_in_window: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM weighing.ticket_alerts
         WHERE scale_id = $1 AND reason = 'immediate' AND settled_at > $2",
    )
    .bind(alert.scale_id)
    .bind(ceiling_window_start(alert.now))
    .fetch_one(&mut *conn)
    .await?;
    let open_batch_since: Option<DateTime<Utc>> = match &alert.catch_up_id {
        Some(catch_up_id) => {
            sqlx::query_scalar(
                "SELECT min(created_at) FROM weighing.ticket_alerts
                 WHERE scale_id = $1 AND catch_up_id = $2 AND status = 'held'
                   AND reason = 'catch_up' AND due_at > $3",
            )
            .bind(alert.scale_id)
            .bind(catch_up_id)
            .bind(alert.now)
            .fetch_one(&mut *conn)
            .await?
        }
        None => None,
    };
    let placement = place(
        alert.now,
        alert.catch_up_id.as_deref(),
        AlertContext {
            immediate_in_window,
            open_batch_since,
        },
    );
    match placement {
        Placement::Send => {
            insert(
                conn,
                alert,
                AlertStatus::Sent,
                AlertReason::Immediate,
                None,
                None,
                Some(alert.now),
            )
            .await?;
            outbox::enqueue_events(conn, std::slice::from_ref(&alert.event)).await?;
        }
        Placement::Hold {
            reason,
            catch_up_id,
            due_at,
        } => {
            insert(
                conn,
                alert,
                AlertStatus::Held,
                reason,
                catch_up_id.as_deref(),
                Some(due_at),
                None,
            )
            .await?;
            if let Some(catch_up_id) = catch_up_id {
                sqlx::query(
                    "UPDATE weighing.ticket_alerts SET due_at = $3
                     WHERE scale_id = $1 AND catch_up_id = $2 AND status = 'held'
                       AND reason = 'catch_up' AND due_at > $4",
                )
                .bind(alert.scale_id)
                .bind(catch_up_id)
                .bind(catch_up_due(alert.now, open_batch_since))
                .bind(alert.now)
                .execute(&mut *conn)
                .await?;
            }
        }
    }
    Ok(())
}

async fn insert(
    conn: &mut PgConnection,
    alert: &AlertRequest,
    status: AlertStatus,
    reason: AlertReason,
    catch_up_id: Option<&str>,
    due_at: Option<DateTime<Utc>>,
    settled_at: Option<DateTime<Utc>>,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO weighing.ticket_alerts
           (ticket_id, company_id, scale_id, status, reason, catch_up_id, due_at, created_at,
            settled_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(alert.ticket_id)
    .bind(alert.company_id)
    .bind(alert.scale_id)
    .bind(status.as_str())
    .bind(reason.as_str())
    .bind(catch_up_id)
    .bind(due_at)
    .bind(alert.now)
    .bind(settled_at)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub struct PgAlertBatch {
    tx: Transaction<'static, Postgres>,
    scale: DueScale,
}

#[async_trait]
impl AlertBatch for PgAlertBatch {
    fn scale(&self) -> &DueScale {
        &self.scale
    }

    async fn settle(
        mut self: Box<Self>,
        settlement: AlertSettlement,
    ) -> Result<(), RepositoryError> {
        let at = settlement.at.unwrap_or_else(Utc::now);
        let update = "UPDATE weighing.ticket_alerts SET status = $2, settled_at = $3
                      WHERE ticket_id = ANY($1) AND status = 'held'";
        for (ids, status) in [
            (&settlement.dropped, AlertStatus::Dropped),
            (&settlement.sent, AlertStatus::Sent),
        ] {
            if ids.is_empty() {
                continue;
            }
            sqlx::query(update)
                .bind(ids)
                .bind(status.as_str())
                .bind(at)
                .execute(&mut *self.tx)
                .await?;
        }
        if let (false, Some(due_at)) = (settlement.postponed.is_empty(), settlement.postponed_to) {
            sqlx::query(
                "UPDATE weighing.ticket_alerts SET due_at = $2
                 WHERE ticket_id = ANY($1) AND status = 'held'",
            )
            .bind(&settlement.postponed)
            .bind(due_at)
            .execute(&mut *self.tx)
            .await?;
        }
        for action in &settlement.actions {
            outbox::enqueue(&mut self.tx, action, &[]).await?;
        }
        outbox::enqueue_events(&mut self.tx, &settlement.events).await?;
        self.tx.commit().await?;
        Ok(())
    }
}

type DueRow = (
    Uuid,
    String,
    DateTime<Utc>,
    Option<String>,
    String,
    Option<String>,
    DateTime<Utc>,
    DateTime<Utc>,
    bool,
    bool,
    Option<String>,
    Option<String>,
    bool,
    Option<String>,
);

pub async fn begin(
    pool: &PgPool,
    now: DateTime<Utc>,
    tried_scales: &mut Vec<Uuid>,
) -> Result<Option<Box<dyn AlertBatch>>, RepositoryError> {
    loop {
        let candidate: Option<Uuid> = sqlx::query_scalar(
            "SELECT scale_id FROM weighing.ticket_alerts
             WHERE status = 'held' AND due_at <= $1 AND NOT (scale_id = ANY($2))
             ORDER BY due_at LIMIT 1",
        )
        .bind(now)
        .bind(&*tried_scales)
        .fetch_optional(pool)
        .await?;
        let Some(scale_id) = candidate else {
            return Ok(None);
        };
        tried_scales.push(scale_id);
        let mut tx = pool.begin().await?;
        hold_scale(&mut tx, scale_id).await?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT ticket_id FROM weighing.ticket_alerts
             WHERE scale_id = $1 AND status = 'held' AND due_at <= $2
             ORDER BY ticket_id
             FOR UPDATE SKIP LOCKED",
        )
        .bind(scale_id)
        .bind(now)
        .fetch_all(&mut *tx)
        .await?;
        if ids.is_empty() {
            continue;
        }
        let header: (Uuid, String, Uuid) = sqlx::query_as(
            "SELECT company_id, name, responsible_user_id FROM weighing.scales WHERE id = $1",
        )
        .bind(scale_id)
        .fetch_one(&mut *tx)
        .await?;
        let rows: Vec<DueRow> = sqlx::query_as(
            "SELECT a.ticket_id, t.scale_code, t.second_weighing_at, tp.name, a.reason,
                    a.catch_up_id, a.due_at, a.created_at,
                    (k.stock_status = 'awaiting_links' AND t.deleted_at IS NULL
                     AND NOT EXISTS (
                       SELECT 1 FROM weighing.ticket_scale_removals r
                       WHERE r.ticket_id = t.id
                         AND r.status IN ('open', 'reverting', 'in_review', 'excluded'))),
                    COALESCE(pa.product_id IS NULL, FALSE), pa.external_id, p.name,
                    (tp.ticket_id IS NULL OR (ra.partner_id IS NULL AND NOT ra.own_stock)),
                    ra.external_id
             FROM weighing.ticket_alerts a
             JOIN weighing.tickets t ON t.id = a.ticket_id
             JOIN weighing.ticket_stock k ON k.ticket_id = a.ticket_id
             LEFT JOIN weighing.ticket_products p ON p.ticket_id = a.ticket_id
             LEFT JOIN weighing.product_aliases pa ON pa.id = p.alias_id
             LEFT JOIN weighing.ticket_participants tp
               ON tp.ticket_id = a.ticket_id AND tp.partner_type = 'producer'
             LEFT JOIN weighing.participant_aliases ra ON ra.id = tp.alias_id
             WHERE a.ticket_id = ANY($1)
             ORDER BY t.second_weighing_at, a.ticket_id",
        )
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await?;
        let last_catch_up_summary_at: Option<DateTime<Utc>> = sqlx::query_scalar(
            "SELECT max(settled_at) FROM weighing.ticket_alerts
             WHERE scale_id = $1 AND reason = 'catch_up' AND status = 'sent'
               AND settled_at > $2",
        )
        .bind(scale_id)
        .bind(catch_up_summary_gap_start(now))
        .fetch_one(&mut *tx)
        .await?;
        let mut alerts = Vec::with_capacity(rows.len());
        for row in rows {
            let (
                ticket_id,
                scale_code,
                second_weighing_at,
                producer_name,
                reason,
                catch_up_id,
                due_at,
                created_at,
                awaiting,
                product_missing,
                product_code,
                product_name,
                producer_missing,
                producer_code,
            ) = row;
            let reason = reason
                .parse::<AlertReason>()
                .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?;
            alerts.push(DueAlert {
                ticket_id,
                scale_code,
                second_weighing_at,
                producer_name,
                reason,
                catch_up_id,
                due_at,
                created_at,
                awaiting,
                missing_product: product_code.filter(|_| product_missing).map(|code| {
                    MissingProduct {
                        code,
                        name: product_name,
                    }
                }),
                missing_producer: producer_missing.then_some(MissingProducer {
                    code: producer_code,
                }),
            });
        }
        return Ok(Some(Box::new(PgAlertBatch {
            tx,
            scale: DueScale {
                company_id: header.0,
                scale_id,
                scale_name: header.1,
                responsible_user_id: header.2,
                alerts,
                last_catch_up_summary_at,
            },
        })));
    }
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::infra::database::testing::PgWorld;

    async fn insert_row(
        pool: &PgPool,
        ticket_id: Uuid,
        status: &str,
        reason: &str,
        catch_up_id: Option<&str>,
        due: bool,
        settled: bool,
    ) -> String {
        let result = sqlx::query(
            "INSERT INTO weighing.ticket_alerts
               (ticket_id, company_id, scale_id, status, reason, catch_up_id, due_at, created_at,
                settled_at)
             VALUES ($1, $2, $2, $3, $4, $5, CASE WHEN $6 THEN now() END, now(),
                     CASE WHEN $7 THEN now() END)",
        )
        .bind(ticket_id)
        .bind(Uuid::nil())
        .bind(status)
        .bind(reason)
        .bind(catch_up_id)
        .bind(due)
        .bind(settled)
        .execute(pool)
        .await;
        match result {
            Err(sqlx::Error::Database(error)) => error.constraint().unwrap_or("none").to_string(),
            Err(other) => panic!("{other:?}"),
            Ok(_) => "accepted".to_string(),
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_table_enforces_its_shape_and_follows_the_ticket(pool: PgPool) {
        let pg = PgWorld::new(pool.clone()).await;
        let ticket = pg.import(pg.request()).await.id();

        assert_eq!(
            insert_row(&pool, ticket, "held", "immediate", None, true, false).await,
            "ticket_alerts_due_at_check"
        );
        assert_eq!(
            insert_row(&pool, ticket, "held", "night", None, false, false).await,
            "ticket_alerts_due_at_check"
        );
        assert_eq!(
            insert_row(&pool, ticket, "held", "catch_up", None, true, false).await,
            "ticket_alerts_catch_up_id_check"
        );
        assert_eq!(
            insert_row(&pool, ticket, "held", "night", Some("a"), true, false).await,
            "ticket_alerts_catch_up_id_check"
        );
        assert_eq!(
            insert_row(&pool, ticket, "held", "night", None, true, true).await,
            "ticket_alerts_settled_at_check"
        );
        assert_eq!(
            insert_row(&pool, ticket, "sent", "night", None, true, false).await,
            "ticket_alerts_settled_at_check"
        );
        assert_eq!(
            insert_row(&pool, ticket, "lost", "night", None, true, true).await,
            "ticket_alerts_status_check"
        );
        assert_eq!(
            insert_row(&pool, ticket, "held", "night", None, true, false).await,
            "accepted"
        );
        assert_eq!(
            insert_row(&pool, ticket, "held", "night", None, true, false).await,
            "ticket_alerts_pkey"
        );

        sqlx::query("DELETE FROM weighing.tickets WHERE id = $1")
            .bind(ticket)
            .execute(&pool)
            .await
            .unwrap();
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM weighing.ticket_alerts")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 0);
    }
}
