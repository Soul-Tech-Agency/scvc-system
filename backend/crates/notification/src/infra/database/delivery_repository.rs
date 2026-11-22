use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{DomainError, RepositoryError, inbox, outbox};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::application::repositories::{DeliveryRepository, PurgeAction};
use crate::enterprise::entities::{Delivery, DeliveryFields};

const INBOX: &str = "notification.inbox";

const LIST_BY_EVENT: &str = "
SELECT id, event_id, user_id, channel, destination, template, provider_message_id, sent_at
FROM notification.deliveries
WHERE event_id = $1
ORDER BY sent_at, id";

const INSERT: &str = "
INSERT INTO notification.deliveries (id, event_id, user_id, channel, destination, template, provider_message_id, sent_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8)";

const DELETE_BY_USER: &str = "DELETE FROM notification.deliveries WHERE user_id = $1";

const DELETE_SENT_BEFORE: &str = "
DELETE FROM notification.deliveries
WHERE id IN (
  SELECT id FROM notification.deliveries
  WHERE sent_at < $1
  ORDER BY sent_at
  LIMIT $2
  FOR UPDATE SKIP LOCKED
)";

#[derive(FromRow)]
struct DeliveryRow {
    id: Uuid,
    event_id: Uuid,
    user_id: Uuid,
    channel: String,
    destination: String,
    template: String,
    provider_message_id: Option<String>,
    sent_at: DateTime<Utc>,
}

impl DeliveryRow {
    fn into_delivery(self) -> Result<Delivery, RepositoryError> {
        Delivery::restore(
            self.id,
            DeliveryFields {
                event_id: self.event_id,
                user_id: self.user_id,
                channel: self.channel.parse().map_err(corrupt)?,
                destination: self.destination,
                template: self.template.parse().map_err(corrupt)?,
                provider_message_id: self.provider_message_id,
                sent_at: self.sent_at,
            },
        )
        .map_err(corrupt)
    }
}

fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

pub(crate) struct PgDeliveryRepository {
    pool: PgPool,
}

impl PgDeliveryRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl DeliveryRepository for PgDeliveryRepository {
    async fn is_processed(&self, entry: &InboxEntry) -> Result<bool, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::contains(&mut conn, INBOX, entry).await
    }

    async fn list_by_event(&self, event_id: Uuid) -> Result<Vec<Delivery>, RepositoryError> {
        sqlx::query_as::<_, DeliveryRow>(LIST_BY_EVENT)
            .bind(event_id)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(DeliveryRow::into_delivery)
            .collect()
    }

    async fn register(
        &self,
        delivery: &Delivery,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(INSERT)
            .bind(delivery.id())
            .bind(delivery.event_id())
            .bind(delivery.user_id())
            .bind(delivery.channel().as_str())
            .bind(delivery.destination())
            .bind(delivery.template().as_str())
            .bind(delivery.provider_message_id())
            .bind(delivery.sent_at())
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        Ok(tx.commit().await?)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<bool, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await
    }

    async fn purge_user(
        &self,
        user_id: Uuid,
        entry: &InboxEntry,
        action: &PurgeAction<'_>,
    ) -> Result<Option<u64>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(None);
        }
        let deleted = sqlx::query(DELETE_BY_USER)
            .bind(user_id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        outbox::enqueue(&mut tx, &action(deleted), &[]).await?;
        tx.commit().await?;
        Ok(Some(deleted))
    }

    async fn purge_sent_before(
        &self,
        before: DateTime<Utc>,
        limit: i64,
    ) -> Result<u64, RepositoryError> {
        Ok(sqlx::query(DELETE_SENT_BEFORE)
            .bind(before)
            .bind(limit)
            .execute(&self.pool)
            .await?
            .rows_affected())
    }

    async fn record_action(&self, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}
