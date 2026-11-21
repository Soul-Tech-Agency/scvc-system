use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::value_objects::Channel;
use shared_kernel::{Caller, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::PgDeliveryRepository;
use crate::application::repositories::DeliveryRepository;
use crate::enterprise::entities::Delivery;
use crate::enterprise::entities::delivery::tests::fields;
use crate::enterprise::value_objects::Template;

const OUTBOX_MIGRATION: &str =
    include_str!("../../../../../../app/migrations/20261120000000_create_outbox_events.up.sql");

async fn create_outbox(pool: &PgPool) {
    sqlx::raw_sql("CREATE SCHEMA outbox")
        .execute(pool)
        .await
        .unwrap();
    sqlx::raw_sql(OUTBOX_MIGRATION).execute(pool).await.unwrap();
}

fn action(entity_id: Uuid) -> ActionPerformed {
    ActionPerformed::new(
        &Caller::system(None),
        "notification.delivery.register",
        "delivery",
        entity_id,
    )
}

fn entry(subscriber: &'static str) -> InboxEntry {
    InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber,
    }
}

async fn outbox_types(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT event_type FROM outbox.events ORDER BY created_at, id")
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn saved(repository: &PgDeliveryRepository, delivery: Delivery) -> Delivery {
    repository
        .register(&delivery, &action(delivery.id()))
        .await
        .unwrap();
    delivery
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn register_saves_the_delivery_with_its_action(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgDeliveryRepository::new(pool.clone());
    let event_id = Uuid::now_v7();
    let user_id = Uuid::now_v7();
    let mut whatsapp = fields(event_id, user_id, Channel::WhatsApp);
    whatsapp.destination = "+5514999999999".into();
    whatsapp.template = Template::MemberAdded;
    whatsapp.provider_message_id = None;
    let email = saved(
        &repository,
        Delivery::new(fields(event_id, user_id, Channel::Email)).unwrap(),
    )
    .await;
    let whatsapp = saved(&repository, Delivery::new(whatsapp).unwrap()).await;

    let stored = repository.list_by_event(event_id).await.unwrap();

    assert_eq!(stored.len(), 2);
    let stored_email = stored.iter().find(|d| d.id() == email.id()).unwrap();
    assert_eq!(stored_email.destination(), "ana@example.com");
    assert_eq!(stored_email.template(), Template::LoginCode);
    assert_eq!(stored_email.provider_message_id(), Some("msg-1"));
    let stored_whatsapp = stored.iter().find(|d| d.id() == whatsapp.id()).unwrap();
    assert_eq!(stored_whatsapp.channel(), Channel::WhatsApp);
    assert_eq!(stored_whatsapp.template(), Template::MemberAdded);
    assert_eq!(stored_whatsapp.provider_message_id(), None);
    assert!(
        repository
            .list_by_event(Uuid::now_v7())
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        outbox_types(&pool).await,
        vec!["ActionPerformed", "ActionPerformed"]
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_second_delivery_for_the_same_event_user_and_channel_is_a_conflict(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgDeliveryRepository::new(pool.clone());
    let event_id = Uuid::now_v7();
    let user_id = Uuid::now_v7();
    saved(
        &repository,
        Delivery::new(fields(event_id, user_id, Channel::Email)).unwrap(),
    )
    .await;
    let again = Delivery::new(fields(event_id, user_id, Channel::Email)).unwrap();

    let result = repository.register(&again, &action(again.id())).await;

    assert!(matches!(
        result,
        Err(RepositoryError::Conflict(constraint)) if constraint == "deliveries_event_user_channel_key"
    ));
    assert_eq!(outbox_types(&pool).await.len(), 1);
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_table_rejects_an_unknown_channel_or_template(pool: PgPool) {
    create_outbox(&pool).await;
    let insert = |channel: &'static str, template: &'static str| {
        sqlx::query(
            "INSERT INTO notification.deliveries (id, event_id, user_id, channel, destination, template, sent_at)
             VALUES ($1, $2, $3, $4, 'ana@example.com', $5, now())",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(channel)
        .bind(template)
    };

    assert!(insert("sms", "login_code").execute(&pool).await.is_err());
    assert!(insert("email", "sms_code").execute(&pool).await.is_err());
    assert!(
        insert("email", "company_purged_notice")
            .execute(&pool)
            .await
            .is_ok()
    );
    assert!(
        insert("whatsapp", "tickets_awaiting_stock")
            .execute(&pool)
            .await
            .is_ok()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn record_inbox_writes_once(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgDeliveryRepository::new(pool.clone());
    let entry = entry("notification.LoginCodeRequested");

    assert!(!repository.is_processed(&entry).await.unwrap());
    assert!(repository.record_inbox(&entry).await.unwrap());
    assert!(!repository.record_inbox(&entry).await.unwrap());
    assert!(repository.is_processed(&entry).await.unwrap());
}

#[sqlx::test(migrator = "crate::MIGRATOR")]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn purge_user_deletes_only_their_deliveries_once_per_event(pool: PgPool) {
    create_outbox(&pool).await;
    let repository = PgDeliveryRepository::new(pool.clone());
    let event_id = Uuid::now_v7();
    let user_id = Uuid::now_v7();
    let other = Uuid::now_v7();
    for (user, channel) in [
        (user_id, Channel::Email),
        (user_id, Channel::WhatsApp),
        (other, Channel::Email),
    ] {
        saved(
            &repository,
            Delivery::new(fields(event_id, user, channel)).unwrap(),
        )
        .await;
    }
    let entry = entry("notification.UserPurged");
    let purge_action = |deleted: u64| {
        ActionPerformed::new(
            &Caller::system(None),
            "notification.user_purged",
            "user",
            user_id,
        )
        .after(json!({ "deliveries": deleted }))
    };

    let first = repository
        .purge_user(user_id, &entry, &purge_action)
        .await
        .unwrap();
    let second = repository
        .purge_user(user_id, &entry, &purge_action)
        .await
        .unwrap();

    assert_eq!(first, Some(2));
    assert_eq!(second, None);
    let left = repository.list_by_event(event_id).await.unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].user_id(), other);
    let after: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT payload -> 'payload' -> 'after' FROM outbox.events WHERE payload -> 'payload' ->> 'action' = 'notification.user_purged'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(after, vec![json!({ "deliveries": 2 })]);
    assert!(repository.is_processed(&entry).await.unwrap());
}
