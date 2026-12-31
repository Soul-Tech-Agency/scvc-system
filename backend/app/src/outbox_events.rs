use std::error::Error;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::json;
use shared_kernel::events::{
    ActionPerformed, CompanyExportReady, CompanyPurged, Event, EventEnvelope, EventSubscriber,
    RequestHandled,
};
use shared_kernel::{Actor, outbox};
use sqlx::PgPool;

/// What still counts after the purge, so a failed one goes back to the queue: the history, whose
/// content `audit` clears on arrival, and the notice that the company's file is ready.
const KEPT_TYPES: [&str; 3] = [
    ActionPerformed::TYPE,
    RequestHandled::TYPE,
    CompanyExportReady::TYPE,
];

/// Deletes the events of a purged company that nobody will deliver. It is registered last, because
/// the types that are delivered are the ones of the subscribers before it.
pub struct CompanyPurgedSubscriber {
    pool: PgPool,
    delivered_types: Vec<String>,
}

impl CompanyPurgedSubscriber {
    pub fn new(pool: PgPool, others: &[Arc<dyn EventSubscriber>]) -> Self {
        Self {
            pool,
            delivered_types: others
                .iter()
                .map(|subscriber| subscriber.event_type().to_string())
                .collect(),
        }
    }
}

#[async_trait]
impl EventSubscriber for CompanyPurgedSubscriber {
    fn name(&self) -> &'static str {
        "outbox.CompanyPurged"
    }

    fn event_type(&self) -> &'static str {
        CompanyPurged::TYPE
    }

    /// Handling the event again deletes what failed for good since then.
    async fn handle(&self, event: &EventEnvelope) -> Result<(), Box<dyn Error + Send + Sync>> {
        let payload: CompanyPurged = event
            .decode()
            .map_err(|_| "could not decode the CompanyPurged payload")?;
        let mut transaction = self.pool.begin().await?;
        let deleted = outbox::purge_company(
            &mut transaction,
            payload.company_id,
            &self.delivered_types,
            &KEPT_TYPES,
        )
        .await?;
        let events: i64 = deleted.iter().map(|(_, count)| count).sum();
        if events > 0 {
            let action = ActionPerformed::new(
                &Actor::system(event.request_id, payload.company_id),
                "outbox.company_purged",
                "company",
                payload.company_id,
            )
            .after(json!({ "events": events }));
            outbox::enqueue(&mut transaction, &action, &[]).await?;
        }
        transaction.commit().await?;
        if events > 0 {
            tracing::info!(event_id = %event.id, events, types = ?deleted, "events of a purged company deleted");
        }
        tracing::debug!(event_id = %event.id, "CompanyPurged handled");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;
    use shared_kernel::Caller;
    use uuid::Uuid;

    use super::*;

    #[sqlx::test]
    async fn records_one_change_with_the_count_and_none_when_nothing_was_left(pool: PgPool) {
        let company_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO outbox.events (id, event_type, payload)
             SELECT gen_random_uuid(), 'Retired',
                    jsonb_build_object('payload', jsonb_build_object('company_id', $1::uuid))
             FROM generate_series(1, 2)",
        )
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();
        let subscriber = CompanyPurgedSubscriber {
            pool: pool.clone(),
            delivered_types: vec![ActionPerformed::TYPE.to_string()],
        };
        let event = EventEnvelope::new(&Caller::system(None), &CompanyPurged { company_id });

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let left: Vec<Value> = sqlx::query_scalar("SELECT payload -> 'payload' FROM outbox.events")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0]["action"], "outbox.company_purged");
        assert_eq!(left[0]["entity_id"], json!(company_id));
        assert_eq!(left[0]["after"], json!({ "events": 2 }));
    }

    #[sqlx::test]
    async fn a_failed_history_record_or_notice_of_the_file_goes_back_to_the_queue(pool: PgPool) {
        let company_id = Uuid::now_v7();
        let kept = ["ActionPerformed", "CompanyExportReady", "RequestHandled"];
        let failed = [&kept[..], &["PartnerPurged"]].concat();
        sqlx::query(
            "INSERT INTO outbox.events (id, event_type, payload, attempts, failed_at)
             SELECT gen_random_uuid(), event_type,
                    jsonb_build_object('payload', jsonb_build_object('company_id', $1::uuid)),
                    10, now()
             FROM UNNEST($2::text[]) AS event_type",
        )
        .bind(company_id)
        .bind(&failed)
        .execute(&pool)
        .await
        .unwrap();
        let subscriber = CompanyPurgedSubscriber {
            pool: pool.clone(),
            delivered_types: failed.iter().map(|name| name.to_string()).collect(),
        };
        let event = EventEnvelope::new(&Caller::system(None), &CompanyPurged { company_id });

        subscriber.handle(&event).await.unwrap();

        let queued: Vec<(String, bool, i32)> = sqlx::query_as(
            "SELECT event_type, failed_at IS NOT NULL, attempts FROM outbox.events
             WHERE payload -> 'payload' ->> 'action' IS DISTINCT FROM 'outbox.company_purged'
             ORDER BY event_type",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(queued, kept.map(|name| (name.to_string(), false, 0)));
    }
}
