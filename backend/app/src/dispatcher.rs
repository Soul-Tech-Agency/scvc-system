use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use shared_kernel::RepositoryError;
use shared_kernel::events::{EventEnvelope, EventSubscriber};
use shared_kernel::outbox;
use sqlx::PgPool;
use sqlx::postgres::PgListener;
use tokio::sync::watch;

const CHANNEL: &str = "outbox";
const BATCH: i64 = 20;
const FALLBACK: Duration = Duration::from_secs(5);

pub struct Dispatcher {
    pool: PgPool,
    subscribers: HashMap<&'static str, Vec<Arc<dyn EventSubscriber>>>,
    event_types: Vec<String>,
}

impl Dispatcher {
    pub fn new(pool: PgPool, subscribers: Vec<Arc<dyn EventSubscriber>>) -> Self {
        let mut by_type: HashMap<&'static str, Vec<Arc<dyn EventSubscriber>>> = HashMap::new();
        for subscriber in subscribers {
            by_type
                .entry(subscriber.event_type())
                .or_default()
                .push(subscriber);
        }
        let mut event_types: Vec<String> = by_type.keys().map(|t| t.to_string()).collect();
        event_types.sort();
        Self {
            pool,
            subscribers: by_type,
            event_types,
        }
    }

    pub async fn run(self, mut shutdown: watch::Receiver<bool>) {
        let mut listener = None;
        loop {
            if listener.is_none() {
                listener = self.listen().await;
            }
            if let Err(error) = self.drain().await {
                tracing::error!(error = %error, "outbox dispatch failed");
            }
            tokio::select! {
                _ = shutdown.changed() => break,
                _ = tokio::time::sleep(FALLBACK) => {}
                notified = wait(&mut listener) => {
                    if !notified {
                        listener = None;
                    }
                }
            }
        }
    }

    async fn listen(&self) -> Option<PgListener> {
        let result = async {
            let mut listener = PgListener::connect_with(&self.pool).await?;
            listener.listen(CHANNEL).await?;
            Ok::<_, sqlx::Error>(listener)
        }
        .await;
        match result {
            Ok(listener) => Some(listener),
            Err(error) => {
                tracing::warn!(error = %error, "outbox listener unavailable, polling only");
                None
            }
        }
    }

    pub async fn drain(&self) -> Result<(), RepositoryError> {
        if self.event_types.is_empty() {
            return Ok(());
        }
        while self.dispatch_batch().await? > 0 {}
        Ok(())
    }

    async fn dispatch_batch(&self) -> Result<usize, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(unexpected)?;
        let claimed = outbox::claim(&mut tx, &self.event_types, BATCH).await?;
        for event in &claimed.events {
            match self.deliver(event).await {
                Ok(()) => outbox::delete(&mut tx, event.id).await?,
                Err(error) => {
                    outbox::retry(&mut tx, event.id, &error).await?;
                    if has_failed(&mut tx, event).await? {
                        tracing::error!(event_id = %event.id, event_type = %event.event_type, "event failed for good");
                    }
                }
            }
        }
        tx.commit().await.map_err(unexpected)?;
        Ok(claimed.rows)
    }

    async fn deliver(&self, event: &EventEnvelope) -> Result<(), String> {
        let mut errors = Vec::new();
        for subscriber in self
            .subscribers
            .get(event.event_type.as_str())
            .into_iter()
            .flatten()
        {
            if let Err(error) = subscriber.handle(event).await {
                tracing::warn!(event_id = %event.id, event_type = %event.event_type, subscriber = subscriber.name(), "subscriber failed");
                errors.push(format!("{}: {error}", subscriber.name()));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("; "))
        }
    }
}

async fn wait(listener: &mut Option<PgListener>) -> bool {
    match listener {
        Some(listener) => listener.recv().await.is_ok(),
        None => std::future::pending().await,
    }
}

async fn has_failed(
    conn: &mut sqlx::PgConnection,
    event: &EventEnvelope,
) -> Result<bool, RepositoryError> {
    sqlx::query_scalar("SELECT failed_at IS NOT NULL FROM outbox.events WHERE id = $1")
        .bind(event.id)
        .fetch_optional(&mut *conn)
        .await
        .map(|failed| failed.unwrap_or(false))
        .map_err(unexpected)
}

fn unexpected(error: sqlx::Error) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;
    use shared_kernel::Caller;
    use shared_kernel::events::{UserConfirmed, UserPurged};
    use uuid::Uuid;

    use super::*;

    struct Recorder {
        name: &'static str,
        event_type: &'static str,
        fail: bool,
        seen: Mutex<Vec<Uuid>>,
    }

    impl Recorder {
        fn new(name: &'static str, event_type: &'static str, fail: bool) -> Arc<Self> {
            Arc::new(Self {
                name,
                event_type,
                fail,
                seen: Mutex::new(Vec::new()),
            })
        }
    }

    #[async_trait]
    impl EventSubscriber for Recorder {
        fn name(&self) -> &'static str {
            self.name
        }

        fn event_type(&self) -> &'static str {
            self.event_type
        }

        async fn handle(
            &self,
            event: &EventEnvelope,
        ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
            self.seen.lock().unwrap().push(event.id);
            if self.fail {
                return Err("boom".into());
            }
            Ok(())
        }
    }

    async fn publish(pool: &PgPool, events: &[EventEnvelope]) {
        let mut conn = pool.acquire().await.unwrap();
        outbox::enqueue_events(&mut conn, events).await.unwrap();
    }

    fn confirmed() -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(None),
            &UserConfirmed {
                user_id: Uuid::now_v7(),
            },
        )
    }

    async fn row(pool: &PgPool, id: Uuid) -> Option<(i32, Option<String>, bool)> {
        sqlx::query_as(
            "SELECT attempts, last_error, failed_at IS NOT NULL FROM outbox.events WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(pool)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn takes_only_event_types_with_subscribers() {
        let pool = PgPool::connect_lazy("postgres://localhost/unused").unwrap();
        let dispatcher = Dispatcher::new(
            pool,
            vec![
                Recorder::new("party.UserConfirmed", "UserConfirmed", false),
                Recorder::new("auth.UserPurged", "UserPurged", false),
                Recorder::new("audit.UserPurged", "UserPurged", false),
            ],
        );

        assert_eq!(
            dispatcher.event_types,
            vec!["UserConfirmed".to_string(), "UserPurged".to_string()]
        );
        assert_eq!(dispatcher.subscribers["UserPurged"].len(), 2);
    }

    #[sqlx::test(migrations = "./migrations")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn delivers_to_every_subscriber_and_deletes(pool: PgPool) {
        let first = Recorder::new("a.UserConfirmed", "UserConfirmed", false);
        let second = Recorder::new("b.UserConfirmed", "UserConfirmed", false);
        let event = confirmed();
        publish(&pool, std::slice::from_ref(&event)).await;

        Dispatcher::new(pool.clone(), vec![first.clone(), second.clone()])
            .drain()
            .await
            .unwrap();

        assert_eq!(*first.seen.lock().unwrap(), vec![event.id]);
        assert_eq!(*second.seen.lock().unwrap(), vec![event.id]);
        assert_eq!(row(&pool, event.id).await, None);
    }

    #[sqlx::test(migrations = "./migrations")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn keeps_draining_after_a_batch_where_nothing_decoded(pool: PgPool) {
        sqlx::query(
            "INSERT INTO outbox.events (id, event_type, payload, created_at) \
             SELECT gen_random_uuid(), 'UserConfirmed', '{\"bad\": true}', now() - interval '1 minute' \
             FROM generate_series(1, $1)",
        )
        .bind(BATCH as i32)
        .execute(&pool)
        .await
        .unwrap();
        let subscriber = Recorder::new("a.UserConfirmed", "UserConfirmed", false);
        let event = confirmed();
        publish(&pool, std::slice::from_ref(&event)).await;

        Dispatcher::new(pool.clone(), vec![subscriber.clone()])
            .drain()
            .await
            .unwrap();

        assert_eq!(*subscriber.seen.lock().unwrap(), vec![event.id]);
        assert_eq!(row(&pool, event.id).await, None);
    }

    #[sqlx::test(migrations = "./migrations")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn leaves_events_without_subscribers_in_the_outbox(pool: PgPool) {
        let purged = EventEnvelope::new(
            &Caller::system(None),
            &UserPurged {
                user_id: Uuid::now_v7(),
            },
        );
        publish(&pool, std::slice::from_ref(&purged)).await;

        Dispatcher::new(
            pool.clone(),
            vec![Recorder::new("a.UserConfirmed", "UserConfirmed", false)],
        )
        .drain()
        .await
        .unwrap();

        assert_eq!(row(&pool, purged.id).await, Some((0, None, false)));
    }

    #[sqlx::test(migrations = "./migrations")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn schedules_a_retry_when_a_subscriber_fails(pool: PgPool) {
        let good = Recorder::new("a.UserConfirmed", "UserConfirmed", false);
        let bad = Recorder::new("b.UserConfirmed", "UserConfirmed", true);
        let event = confirmed();
        publish(&pool, std::slice::from_ref(&event)).await;

        Dispatcher::new(pool.clone(), vec![good.clone(), bad])
            .drain()
            .await
            .unwrap();

        assert_eq!(
            row(&pool, event.id).await,
            Some((1, Some("b.UserConfirmed: boom".into()), false))
        );
        assert_eq!(good.seen.lock().unwrap().len(), 1);
    }

    #[sqlx::test(migrations = "./migrations")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn marks_failed_after_the_tenth_attempt_and_clears_sensitive_payload(pool: PgPool) {
        let event = EventEnvelope::new(
            &Caller::system(None),
            &shared_kernel::events::LoginCodeRequested {
                user_id: Uuid::now_v7(),
                purpose: shared_kernel::value_objects::LoginCodePurpose::Login,
                channel: shared_kernel::value_objects::Channel::Email,
                destination: "ana@example.com".into(),
                code: "123456".into(),
                expires_at: chrono::Utc::now(),
            },
        );
        publish(&pool, std::slice::from_ref(&event)).await;
        sqlx::query("UPDATE outbox.events SET attempts = 9 WHERE id = $1")
            .bind(event.id)
            .execute(&pool)
            .await
            .unwrap();
        let failing = Recorder::new(
            "notification.LoginCodeRequested",
            "LoginCodeRequested",
            true,
        );

        Dispatcher::new(pool.clone(), vec![failing])
            .drain()
            .await
            .unwrap();

        assert_eq!(
            row(&pool, event.id).await.map(|r| (r.0, r.2)),
            Some((10, true))
        );
        let payload: serde_json::Value =
            sqlx::query_scalar("SELECT payload FROM outbox.events WHERE id = $1")
                .bind(event.id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(payload, serde_json::json!({}));
    }
}

#[cfg(test)]
mod qa_tests {
    use std::sync::Mutex;

    use async_trait::async_trait;
    use shared_kernel::Caller;
    use shared_kernel::events::UserConfirmed;
    use uuid::Uuid;

    use super::*;

    struct Counting {
        fail_on: Option<Uuid>,
        seen: Mutex<Vec<Uuid>>,
    }

    #[async_trait]
    impl EventSubscriber for Counting {
        fn name(&self) -> &'static str {
            "qa.UserConfirmed"
        }

        fn event_type(&self) -> &'static str {
            "UserConfirmed"
        }

        async fn handle(
            &self,
            event: &EventEnvelope,
        ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
            self.seen.lock().unwrap().push(event.id);
            if self.fail_on == Some(event.id) {
                return Err("boom".into());
            }
            Ok(())
        }
    }

    fn counting(fail_on: Option<Uuid>) -> Arc<Counting> {
        Arc::new(Counting {
            fail_on,
            seen: Mutex::new(Vec::new()),
        })
    }

    fn confirmed() -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(None),
            &UserConfirmed {
                user_id: Uuid::now_v7(),
            },
        )
    }

    async fn publish(pool: &PgPool, events: &[EventEnvelope]) {
        let mut conn = pool.acquire().await.unwrap();
        outbox::enqueue_events(&mut conn, events).await.unwrap();
    }

    async fn remaining(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM outbox.events")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn drains_more_than_one_batch_in_order(pool: PgPool) {
        let events: Vec<EventEnvelope> = (0..45).map(|_| confirmed()).collect();
        publish(&pool, &events).await;
        let subscriber = counting(None);

        Dispatcher::new(pool.clone(), vec![subscriber.clone()])
            .drain()
            .await
            .unwrap();

        let expected: Vec<Uuid> = events.iter().map(|event| event.id).collect();
        assert_eq!(*subscriber.seen.lock().unwrap(), expected);
        assert_eq!(remaining(&pool).await, 0);
    }

    #[sqlx::test(migrations = "./migrations")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn a_failing_event_does_not_hold_back_the_others(pool: PgPool) {
        let events: Vec<EventEnvelope> = (0..3).map(|_| confirmed()).collect();
        publish(&pool, &events).await;
        let subscriber = counting(Some(events[0].id));

        Dispatcher::new(pool.clone(), vec![subscriber.clone()])
            .drain()
            .await
            .unwrap();

        assert_eq!(subscriber.seen.lock().unwrap().len(), 3);
        let left: Vec<(Uuid, i32)> = sqlx::query_as("SELECT id, attempts FROM outbox.events")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(left, vec![(events[0].id, 1)]);
    }

    #[sqlx::test(migrations = "./migrations")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn an_undecodable_row_is_failed_and_the_others_are_delivered(pool: PgPool) {
        let event = confirmed();
        publish(&pool, std::slice::from_ref(&event)).await;
        let broken = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO outbox.events (id, event_type, payload, created_at) \
             VALUES ($1, 'UserConfirmed', '{\"not\": \"an envelope\"}', now() - interval '1 minute')",
        )
        .bind(broken)
        .execute(&pool)
        .await
        .unwrap();
        let subscriber = counting(None);

        Dispatcher::new(pool.clone(), vec![subscriber.clone()])
            .drain()
            .await
            .unwrap();

        assert_eq!(*subscriber.seen.lock().unwrap(), vec![event.id]);
        let left: Vec<(Uuid, bool)> =
            sqlx::query_as("SELECT id, failed_at IS NOT NULL FROM outbox.events")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(left, vec![(broken, true)]);
    }

    #[sqlx::test(migrations = "./migrations")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn the_migration_creates_the_pending_index(pool: PgPool) {
        let definition: String = sqlx::query_scalar(
            "SELECT indexdef FROM pg_indexes WHERE schemaname = 'outbox' AND indexname = 'events_pending_idx'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();

        assert_eq!(
            definition,
            "CREATE INDEX events_pending_idx ON outbox.events USING btree (event_type, created_at, id) WHERE (failed_at IS NULL)"
        );
    }
}
