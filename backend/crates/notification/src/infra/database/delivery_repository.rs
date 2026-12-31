use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::value_objects::Channel;
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{INBOX, corrupt};
use crate::application::repositories::traits::delivery_repository::DeliveryRepository;
use crate::enterprise::entities::delivery::{Delivery, DeliveryRecord};
use crate::enterprise::value_objects::delivery::template::Template;

#[derive(sqlx::FromRow)]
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
        Delivery::restore(DeliveryRecord {
            id: self.id,
            event_id: self.event_id,
            user_id: self.user_id,
            channel: self.channel.parse().map_err(corrupt)?,
            destination: self.destination,
            template: self.template.parse().map_err(corrupt)?,
            provider_message_id: self.provider_message_id,
            sent_at: self.sent_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgDeliveryRepository {
    pool: PgPool,
}

impl PgDeliveryRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl DeliveryRepository for PgDeliveryRepository {
    async fn inbox_contains(&self, entry: &InboxEntry) -> Result<bool, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::contains(&mut conn, INBOX, entry).await
    }

    async fn list_of_event(&self, event_id: Uuid) -> Result<Vec<Delivery>, RepositoryError> {
        sqlx::query_as::<_, DeliveryRow>(
            "SELECT id, event_id, user_id, channel, destination, template, provider_message_id, sent_at
             FROM notification.deliveries
             WHERE event_id = $1
             ORDER BY sent_at, id",
        )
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
        entry: Option<&InboxEntry>,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO notification.deliveries
               (id, event_id, user_id, channel, destination, template, provider_message_id, sent_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(delivery.id())
        .bind(delivery.event_id())
        .bind(delivery.user_id())
        .bind(delivery.channel().as_str())
        .bind(delivery.destination().as_str())
        .bind(delivery.template().as_str())
        .bind(delivery.provider_message_id())
        .bind(delivery.sent_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        if let Some(entry) = entry {
            inbox::record(&mut tx, INBOX, entry).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await?;
        Ok(())
    }

    async fn count_of_user(&self, user_id: Uuid) -> Result<i64, RepositoryError> {
        Ok(
            sqlx::query_scalar("SELECT count(*) FROM notification.deliveries WHERE user_id = $1")
                .bind(user_id)
                .fetch_one(&self.pool)
                .await?,
        )
    }

    async fn count_since(
        &self,
        user_id: Uuid,
        channel: Channel,
        template: Template,
        since: DateTime<Utc>,
    ) -> Result<i64, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT count(*) FROM notification.deliveries
             WHERE user_id = $1 AND channel = $2 AND template = $3 AND sent_at > $4",
        )
        .bind(user_id)
        .bind(channel.as_str())
        .bind(template.as_str())
        .bind(since)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn purge_user(
        &self,
        user_id: Uuid,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }

        sqlx::query("DELETE FROM notification.deliveries WHERE user_id = $1")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use shared_kernel::Caller;

    use super::*;
    use crate::enterprise::value_objects::delivery::destination::Destination;
    use crate::infra::database::testing::{migrate, outbox_types};

    fn action() -> ActionPerformed {
        ActionPerformed::new(
            &Caller::system(None),
            "notification.delivery.register",
            "delivery",
            Uuid::now_v7(),
        )
    }

    fn entry() -> InboxEntry {
        InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "notification.MemberAdded",
        }
    }

    fn delivery(event_id: Uuid, user_id: Uuid, channel: Channel) -> Delivery {
        let destination = match channel {
            Channel::Email => "ana@example.com",
            Channel::WhatsApp => "+5514999999999",
        };
        Delivery::new(
            event_id,
            user_id,
            Destination::new(channel, destination).unwrap(),
            Template::MemberAdded,
            Some("3EB0B430B6F8F1D0E053AC120E0A9E5C"),
        )
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn registers_a_delivery_and_reads_it_back_by_event(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgDeliveryRepository::new(pool.clone());
        let (event_id, user_id) = (Uuid::now_v7(), Uuid::now_v7());
        let saved = delivery(event_id, user_id, Channel::WhatsApp);

        repository.register(&saved, &action(), None).await.unwrap();

        let found = repository.list_of_event(event_id).await.unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id(), saved.id());
        assert_eq!(found[0].user_id(), user_id);
        assert_eq!(found[0].channel(), Channel::WhatsApp);
        assert_eq!(found[0].destination().as_str(), "+5514999999999");
        assert_eq!(found[0].template(), Template::MemberAdded);
        assert_eq!(
            found[0].provider_message_id(),
            Some("3EB0B430B6F8F1D0E053AC120E0A9E5C")
        );
        assert!(
            repository
                .list_of_event(Uuid::now_v7())
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(outbox_types(&pool).await, ["ActionPerformed"]);
    }

    #[sqlx::test(migrations = false)]
    async fn records_the_inbox_entry_with_the_last_delivery(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgDeliveryRepository::new(pool.clone());
        let (event_id, user_id) = (Uuid::now_v7(), Uuid::now_v7());
        let entry = InboxEntry {
            event_id,
            subscriber: "notification.MemberAdded",
        };

        repository
            .register(
                &delivery(event_id, user_id, Channel::Email),
                &action(),
                None,
            )
            .await
            .unwrap();
        assert!(!repository.inbox_contains(&entry).await.unwrap());
        repository
            .register(
                &delivery(event_id, user_id, Channel::WhatsApp),
                &action(),
                Some(&entry),
            )
            .await
            .unwrap();

        assert!(repository.inbox_contains(&entry).await.unwrap());
        assert_eq!(repository.list_of_event(event_id).await.unwrap().len(), 2);
    }

    #[sqlx::test(migrations = false)]
    async fn a_second_delivery_of_the_same_event_user_and_channel_is_a_conflict(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgDeliveryRepository::new(pool.clone());
        let (event_id, user_id) = (Uuid::now_v7(), Uuid::now_v7());
        repository
            .register(
                &delivery(event_id, user_id, Channel::Email),
                &action(),
                None,
            )
            .await
            .unwrap();

        let result = repository
            .register(
                &delivery(event_id, user_id, Channel::Email),
                &action(),
                Some(&entry()),
            )
            .await;

        assert!(matches!(
            result,
            Err(RepositoryError::Conflict(constraint))
                if constraint == "deliveries_event_user_channel_key"
        ));
        assert_eq!(outbox_types(&pool).await, ["ActionPerformed"]);
    }

    #[sqlx::test(migrations = false)]
    async fn records_an_inbox_entry_alone(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgDeliveryRepository::new(pool);
        let entry = entry();

        repository.record_inbox(&entry).await.unwrap();
        repository.record_inbox(&entry).await.unwrap();

        assert!(repository.inbox_contains(&entry).await.unwrap());
    }

    #[sqlx::test(migrations = false)]
    async fn counts_the_recent_deliveries_of_one_user_channel_and_template(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgDeliveryRepository::new(pool.clone());
        let user_id = Uuid::now_v7();
        for (user, channel) in [
            (user_id, Channel::Email),
            (user_id, Channel::Email),
            (user_id, Channel::WhatsApp),
            (Uuid::now_v7(), Channel::Email),
        ] {
            repository
                .register(&delivery(Uuid::now_v7(), user, channel), &action(), None)
                .await
                .unwrap();
        }
        let count = async |template, since| {
            repository
                .count_since(user_id, Channel::Email, template, since)
                .await
                .unwrap()
        };
        let an_hour_ago = Utc::now() - TimeDelta::hours(1);

        assert_eq!(count(Template::MemberAdded, an_hour_ago).await, 2);
        assert_eq!(count(Template::CertificateExpiring, an_hour_ago).await, 0);
        assert_eq!(
            count(Template::MemberAdded, Utc::now() + TimeDelta::hours(1)).await,
            0
        );
    }

    #[sqlx::test(migrations = false)]
    async fn purges_the_deliveries_of_one_user_once(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgDeliveryRepository::new(pool.clone());
        let (user_id, stranger) = (Uuid::now_v7(), Uuid::now_v7());
        let event_id = Uuid::now_v7();
        for (user, channel) in [
            (user_id, Channel::Email),
            (user_id, Channel::WhatsApp),
            (stranger, Channel::Email),
        ] {
            repository
                .register(&delivery(event_id, user, channel), &action(), None)
                .await
                .unwrap();
        }
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "notification.UserPurged",
        };

        assert_eq!(repository.count_of_user(user_id).await.unwrap(), 2);
        assert!(
            repository
                .purge_user(user_id, &action(), &entry)
                .await
                .unwrap()
        );
        assert!(
            !repository
                .purge_user(user_id, &action(), &entry)
                .await
                .unwrap()
        );

        assert_eq!(repository.count_of_user(user_id).await.unwrap(), 0);
        assert_eq!(repository.count_of_user(stranger).await.unwrap(), 1);
        assert_eq!(outbox_types(&pool).await.len(), 4);
    }

    #[sqlx::test(migrations = false)]
    async fn the_table_accepts_every_template_on_every_channel_it_supports(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgDeliveryRepository::new(pool.clone());
        let event_id = Uuid::now_v7();
        let mut saved = 0;

        for template in Template::ALL {
            for channel in template.channels() {
                let destination = match channel {
                    Channel::Email => "ana@example.com",
                    Channel::WhatsApp => "+5514999999999",
                };
                let delivery = Delivery::new(
                    event_id,
                    Uuid::now_v7(),
                    Destination::new(*channel, destination).unwrap(),
                    *template,
                    None,
                )
                .unwrap();

                repository
                    .register(&delivery, &action(), None)
                    .await
                    .unwrap();
                saved += 1;
            }
        }

        let found = repository.list_of_event(event_id).await.unwrap();
        assert_eq!(found.len(), saved);
        for template in Template::ALL {
            assert!(
                found
                    .iter()
                    .any(|delivery| delivery.template() == *template)
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_user_can_get_one_delivery_per_channel_for_an_event_and_per_event(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgDeliveryRepository::new(pool.clone());
        let (first_event, second_event, user_id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());

        for (event_id, channel) in [
            (first_event, Channel::Email),
            (first_event, Channel::WhatsApp),
            (second_event, Channel::Email),
        ] {
            repository
                .register(&delivery(event_id, user_id, channel), &action(), None)
                .await
                .unwrap();
        }

        assert_eq!(repository.count_of_user(user_id).await.unwrap(), 3);
        assert_eq!(
            repository.list_of_event(first_event).await.unwrap().len(),
            2
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_failed_register_leaves_no_audit_event_and_no_inbox_entry(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgDeliveryRepository::new(pool.clone());
        let (event_id, user_id) = (Uuid::now_v7(), Uuid::now_v7());
        let entry = InboxEntry {
            event_id,
            subscriber: "notification.MemberAdded",
        };
        repository
            .register(
                &delivery(event_id, user_id, Channel::Email),
                &action(),
                None,
            )
            .await
            .unwrap();

        repository
            .register(
                &delivery(event_id, user_id, Channel::Email),
                &action(),
                Some(&entry),
            )
            .await
            .unwrap_err();

        assert!(!repository.inbox_contains(&entry).await.unwrap());
        assert_eq!(repository.list_of_event(event_id).await.unwrap().len(), 1);
        assert_eq!(outbox_types(&pool).await, ["ActionPerformed"]);
    }

    #[sqlx::test(migrations = false)]
    async fn the_table_rejects_an_unknown_template_or_channel(pool: PgPool) {
        migrate(&pool).await;

        for (channel, template) in [("sms", "login_code"), ("email", "welcome")] {
            let result = sqlx::query(
                "INSERT INTO notification.deliveries
                   (id, event_id, user_id, channel, destination, template, sent_at)
                 VALUES ($1, $2, $3, $4, 'ana@example.com', $5, now())",
            )
            .bind(Uuid::now_v7())
            .bind(Uuid::now_v7())
            .bind(Uuid::now_v7())
            .bind(channel)
            .bind(template)
            .execute(&pool)
            .await;

            assert!(result.is_err(), "{channel} {template}");
        }
    }
}
