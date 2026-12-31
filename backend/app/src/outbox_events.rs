use std::error::Error;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::json;
use shared_kernel::events::{
    ActionPerformed, CompanyPurged, Event, EventEnvelope, EventSubscriber,
};
use shared_kernel::{Actor, outbox};
use sqlx::PgPool;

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
        let events =
            outbox::purge_company(&mut transaction, payload.company_id, &self.delivered_types)
                .await?;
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
        tracing::debug!(event_id = %event.id, events, "CompanyPurged handled");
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
}
