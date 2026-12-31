use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use shared_kernel::RepositoryError;
use shared_kernel::events::{
    CompanyPurgeRequested, ContactChangeRequested, Event, EventEnvelope, EventSubscriber,
    LoginCodeRequested, UserRegistered,
};
use shared_kernel::outbox;
use sqlx::postgres::PgListener;
use sqlx::{PgConnection, PgPool};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

const BATCH_SIZE: i64 = 20;
const POLL_INTERVAL: Duration = Duration::from_secs(5);
const CHANNEL: &str = "outbox";
const SUBSCRIBER_TIMEOUT: Duration = Duration::from_secs(30);
/// The events that send a code to a person, or that lead to one.
const CODE_EVENTS: [&str; 4] = [
    LoginCodeRequested::TYPE,
    UserRegistered::TYPE,
    ContactChangeRequested::TYPE,
    CompanyPurgeRequested::TYPE,
];

pub struct Dispatcher {
    pool: PgPool,
    subscribers: HashMap<&'static str, Vec<Arc<dyn EventSubscriber>>>,
    event_types: Vec<String>,
    subscriber_timeout: Duration,
}

enum Wake {
    Shutdown,
    Timer,
    Notification,
    ListenerLost,
}

impl Dispatcher {
    /// The dispatcher of the codes, which so don't wait behind the other messages, and the one of
    /// everything else. All the subscribers of an event type stay in the same one, because an event
    /// leaves the outbox when those of the dispatcher that took it succeed.
    pub fn codes_and_others(
        pool: &PgPool,
        subscribers: Vec<Arc<dyn EventSubscriber>>,
    ) -> [Self; 2] {
        let (codes, others): (Vec<_>, Vec<_>) = subscribers
            .into_iter()
            .partition(|subscriber| CODE_EVENTS.contains(&subscriber.event_type()));
        [codes, others].map(|subscribers| Self::new(pool.clone(), subscribers))
    }

    pub fn new(pool: PgPool, subscribers: Vec<Arc<dyn EventSubscriber>>) -> Self {
        let mut by_type: HashMap<&'static str, Vec<Arc<dyn EventSubscriber>>> = HashMap::new();
        for subscriber in subscribers {
            by_type
                .entry(subscriber.event_type())
                .or_default()
                .push(subscriber);
        }
        let event_types = by_type
            .keys()
            .map(|event_type| event_type.to_string())
            .collect();

        Self {
            pool,
            subscribers: by_type,
            event_types,
            subscriber_timeout: SUBSCRIBER_TIMEOUT,
        }
    }

    #[cfg(test)]
    pub(crate) async fn deliver_pending(&self) {
        loop {
            let _ = sqlx::query(
                "UPDATE outbox.events SET next_attempt_at = now() - interval '1 second'
                 WHERE attempts = 0 AND failed_at IS NULL
                   AND next_attempt_at > now() - interval '1 second'",
            )
            .execute(&self.pool)
            .await;
            match self.dispatch_batch().await {
                Ok(0) => break,
                Ok(claimed) => eprintln!("DELIVERED {claimed}"),
                Err(error) => {
                    eprintln!("DISPATCH FAILED {error:?}");
                    break;
                }
            }
        }
    }

    #[cfg(test)]
    fn with_subscriber_timeout(self, subscriber_timeout: Duration) -> Self {
        Self {
            subscriber_timeout,
            ..self
        }
    }

    pub async fn run(self, shutdown: CancellationToken) {
        let mut listener: Option<PgListener> = None;

        while !shutdown.is_cancelled() {
            if listener.is_none() {
                listener = self.listen().await;
            }

            self.drain(&shutdown).await;

            let wake = tokio::select! {
                _ = shutdown.cancelled() => Wake::Shutdown,
                _ = tokio::time::sleep(POLL_INTERVAL) => Wake::Timer,
                received = self.next_notification(&mut listener) => {
                    if received { Wake::Notification } else { Wake::ListenerLost }
                }
            };

            match wake {
                Wake::Shutdown => break,
                Wake::ListenerLost => listener = None,
                Wake::Timer | Wake::Notification => {}
            }
        }

        tracing::info!("outbox dispatcher stopped");
    }

    async fn listen(&self) -> Option<PgListener> {
        let connected = async {
            let mut listener = PgListener::connect_with(&self.pool).await?;
            listener.listen(CHANNEL).await?;
            Ok::<_, sqlx::Error>(listener)
        }
        .await;

        match connected {
            Ok(listener) => Some(listener),
            Err(error) => {
                tracing::warn!(error = %error, "could not listen to the outbox channel; polling only");
                None
            }
        }
    }

    /// Waits for a notice of an event this dispatcher delivers, or for one without a type, which
    /// is for every dispatcher.
    async fn next_notification(&self, listener: &mut Option<PgListener>) -> bool {
        let Some(listener) = listener else {
            return std::future::pending().await;
        };
        loop {
            match listener.recv().await {
                Ok(notice) => {
                    let event_type = notice.payload();
                    if event_type.is_empty() || self.subscribers.contains_key(event_type) {
                        return true;
                    }
                }
                Err(error) => {
                    tracing::warn!(error = %error, "lost the outbox channel");
                    return false;
                }
            }
        }
    }

    async fn drain(&self, shutdown: &CancellationToken) {
        loop {
            match self.dispatch_batch().await {
                Ok(claimed) if claimed == BATCH_SIZE as usize && !shutdown.is_cancelled() => {}
                Ok(_) => break,
                Err(error) => {
                    tracing::error!(error = %error, "outbox dispatch failed");
                    break;
                }
            }
        }
    }

    async fn dispatch_batch(&self) -> Result<usize, RepositoryError> {
        if self.event_types.is_empty() {
            return Ok(0);
        }

        let mut tx = self.pool.begin().await?;
        let events = outbox::claim(&mut tx, &self.event_types, BATCH_SIZE).await?;

        for event in &events {
            let failures = self.deliver(event).await;

            if failures.is_empty() {
                outbox::delete(&mut tx, event.id).await?;
                continue;
            }

            outbox::retry(&mut tx, event.id, &failures.join("; ")).await?;
            if has_failed(&mut tx, event.id).await? {
                tracing::error!(
                    event_id = %event.id,
                    event_type = %event.event_type,
                    "outbox event failed for good"
                );
            }
        }

        tx.commit().await?;
        Ok(events.len())
    }

    async fn deliver(&self, event: &EventEnvelope) -> Vec<String> {
        let mut failures = Vec::new();
        let subscribers = self
            .subscribers
            .get(event.event_type.as_str())
            .map(Vec::as_slice)
            .unwrap_or_default();

        for subscriber in subscribers {
            let name = subscriber.name();
            let handler = Arc::clone(subscriber);
            let envelope = event.clone();
            let mut task = tokio::spawn(async move {
                handler
                    .handle(&envelope)
                    .await
                    .map_err(|error| error.to_string())
            });
            let outcome = match tokio::time::timeout(self.subscriber_timeout, &mut task).await {
                Ok(Ok(result)) => result,
                Ok(Err(_)) => Err("the subscriber panicked".to_string()),
                Err(_) => {
                    task.abort();
                    Err(format!(
                        "the subscriber timed out after {:?}",
                        self.subscriber_timeout
                    ))
                }
            };

            if let Err(error) = outcome {
                tracing::warn!(
                    event_id = %event.id,
                    event_type = %event.event_type,
                    subscriber = name,
                    error = %error,
                    "subscriber failed"
                );
                failures.push(format!("{name}: {error}"));
            }
        }

        failures
    }
}

async fn has_failed(conn: &mut PgConnection, id: Uuid) -> Result<bool, RepositoryError> {
    let failed =
        sqlx::query_scalar("SELECT failed_at IS NOT NULL FROM outbox.events WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *conn)
            .await?;
    Ok(failed)
}

pub async fn requeue_failed(
    pool: &PgPool,
    id: Option<Uuid>,
    event_type: Option<&str>,
) -> Result<u64, RepositoryError> {
    let mut conn = pool.acquire().await?;
    outbox::requeue(&mut conn, id, event_type).await
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use shared_kernel::Caller;
    use shared_kernel::events::{PartnerPurged, UserPurged};

    use super::*;

    fn party_subscribers(pool: &PgPool) -> Vec<Arc<dyn EventSubscriber>> {
        let links = crate::adapters::StaffEmployeeLinks::new(pool.clone());
        party::subscribers(
            pool.clone(),
            Arc::new(links),
            Arc::new(shared_kernel::storage::InMemoryFileStorage::default()),
        )
    }

    #[derive(Clone, Copy)]
    enum Behavior {
        Succeed,
        Fail,
        Panic,
        Hang,
    }

    struct Recorder {
        name: &'static str,
        event_type: &'static str,
        behavior: Behavior,
        received: Mutex<Vec<Uuid>>,
    }

    impl Recorder {
        fn new(name: &'static str, event_type: &'static str, behavior: Behavior) -> Arc<Self> {
            Arc::new(Self {
                name,
                event_type,
                behavior,
                received: Mutex::new(Vec::new()),
            })
        }

        fn received(&self) -> Vec<Uuid> {
            self.received.lock().unwrap().clone()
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
            self.received.lock().unwrap().push(event.id);
            match self.behavior {
                Behavior::Succeed => Ok(()),
                Behavior::Fail => Err("smtp down".into()),
                Behavior::Panic => panic!("subscriber bug"),
                Behavior::Hang => std::future::pending().await,
            }
        }
    }

    #[derive(Debug, sqlx::FromRow)]
    struct Stored {
        attempts: i32,
        last_error: Option<String>,
        failed: bool,
    }

    async fn stored(pool: &PgPool, id: Uuid) -> Option<Stored> {
        sqlx::query_as(
            "SELECT attempts, last_error, failed_at IS NOT NULL AS failed FROM outbox.events WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(pool)
        .await
        .unwrap()
    }

    async fn publish(pool: &PgPool, event: EventEnvelope) -> Uuid {
        let id = event.id;
        let mut tx = pool.begin().await.unwrap();
        outbox::enqueue_events(&mut tx, &[event]).await.unwrap();
        sqlx::query(
            "UPDATE outbox.events SET next_attempt_at = now() - interval '1 second' WHERE id = $1",
        )
        .bind(id)
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
        id
    }

    fn user_purged() -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(None),
            &UserPurged {
                user_id: Uuid::now_v7(),
            },
        )
    }

    fn partner_purged() -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(None),
            &PartnerPurged {
                partner_id: Uuid::now_v7(),
                company_id: Uuid::now_v7(),
            },
        )
    }

    fn login_code_requested() -> EventEnvelope {
        let login_code: LoginCodeRequested = serde_json::from_value(serde_json::json!({
            "user_id": Uuid::now_v7(),
            "purpose": "login",
            "channel": "email",
            "destination": "maria@example.com",
            "code": "123456",
            "expires_at": "2026-10-14T19:00:00Z",
        }))
        .unwrap();
        EventEnvelope::new(&Caller::system(None), &login_code)
    }

    fn dispatcher(pool: &PgPool, subscribers: &[Arc<Recorder>]) -> Dispatcher {
        Dispatcher::new(
            pool.clone(),
            subscribers
                .iter()
                .map(|subscriber| Arc::clone(subscriber) as Arc<dyn EventSubscriber>)
                .collect(),
        )
    }

    #[sqlx::test]
    async fn delivers_an_event_to_every_subscriber_of_its_type_and_deletes_it(pool: PgPool) {
        let auth = Recorder::new("auth.UserPurged", "UserPurged", Behavior::Succeed);
        let audit = Recorder::new("audit.UserPurged", "UserPurged", Behavior::Succeed);
        let id = publish(&pool, user_purged()).await;

        let claimed = dispatcher(&pool, &[auth.clone(), audit.clone()])
            .dispatch_batch()
            .await
            .unwrap();

        assert_eq!(claimed, 1);
        assert_eq!(auth.received(), vec![id]);
        assert_eq!(audit.received(), vec![id]);
        assert!(stored(&pool, id).await.is_none());
    }

    #[sqlx::test]
    async fn leaves_events_without_subscribers_waiting(pool: PgPool) {
        let auth = Recorder::new("auth.UserPurged", "UserPurged", Behavior::Succeed);
        let id = publish(&pool, partner_purged()).await;

        dispatcher(&pool, std::slice::from_ref(&auth))
            .dispatch_batch()
            .await
            .unwrap();

        assert!(auth.received().is_empty());
        let waiting = stored(&pool, id).await.unwrap();
        assert_eq!(waiting.attempts, 0);
        assert!(!waiting.failed);
    }

    #[sqlx::test]
    async fn without_subscribers_takes_nothing(pool: PgPool) {
        let id = publish(&pool, user_purged()).await;

        let claimed = dispatcher(&pool, &[]).dispatch_batch().await.unwrap();

        assert_eq!(claimed, 0);
        assert!(stored(&pool, id).await.is_some());
    }

    #[sqlx::test]
    async fn schedules_a_retry_when_a_subscriber_fails(pool: PgPool) {
        let auth = Recorder::new("auth.UserPurged", "UserPurged", Behavior::Succeed);
        let notification = Recorder::new("notification.UserPurged", "UserPurged", Behavior::Fail);
        let id = publish(&pool, user_purged()).await;

        dispatcher(&pool, &[auth.clone(), notification.clone()])
            .dispatch_batch()
            .await
            .unwrap();

        assert_eq!(auth.received(), vec![id]);
        assert_eq!(notification.received(), vec![id]);
        let retried = stored(&pool, id).await.unwrap();
        assert_eq!(retried.attempts, 1);
        assert!(!retried.failed);
        assert_eq!(
            retried.last_error.as_deref(),
            Some("notification.UserPurged: smtp down")
        );
    }

    #[sqlx::test]
    async fn a_panicking_subscriber_counts_as_a_failure(pool: PgPool) {
        let broken = Recorder::new("audit.UserPurged", "UserPurged", Behavior::Panic);
        let id = publish(&pool, user_purged()).await;

        dispatcher(&pool, &[broken]).dispatch_batch().await.unwrap();

        let retried = stored(&pool, id).await.unwrap();
        assert_eq!(retried.attempts, 1);
        assert_eq!(
            retried.last_error.as_deref(),
            Some("audit.UserPurged: the subscriber panicked")
        );
    }

    #[test]
    fn a_subscriber_has_thirty_seconds() {
        assert_eq!(SUBSCRIBER_TIMEOUT, Duration::from_secs(30));
    }

    #[sqlx::test]
    async fn a_subscriber_that_hangs_counts_as_a_failure_and_the_batch_goes_on(pool: PgPool) {
        let hung = Recorder::new("notification.UserPurged", "UserPurged", Behavior::Hang);
        let steady = Recorder::new("audit.UserPurged", "UserPurged", Behavior::Succeed);
        let id = publish(&pool, user_purged()).await;

        let dispatched = tokio::time::timeout(
            Duration::from_secs(5),
            dispatcher(&pool, &[hung.clone(), steady.clone()])
                .with_subscriber_timeout(Duration::from_millis(100))
                .dispatch_batch(),
        )
        .await;

        assert_eq!(dispatched.unwrap().unwrap(), 1);
        assert_eq!(hung.received(), vec![id]);
        assert_eq!(steady.received(), vec![id]);
        let retried = stored(&pool, id).await.unwrap();
        assert_eq!(retried.attempts, 1);
        assert!(!retried.failed);
        assert_eq!(
            retried.last_error.as_deref(),
            Some("notification.UserPurged: the subscriber timed out after 100ms")
        );
    }

    #[sqlx::test]
    async fn keeps_an_event_that_fails_for_good(pool: PgPool) {
        let notification = Recorder::new("notification.UserPurged", "UserPurged", Behavior::Fail);
        let id = publish(&pool, user_purged()).await;
        sqlx::query("UPDATE outbox.events SET attempts = 9 WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();

        dispatcher(&pool, &[notification])
            .dispatch_batch()
            .await
            .unwrap();

        let failed = stored(&pool, id).await.unwrap();
        assert_eq!(failed.attempts, 10);
        assert!(failed.failed);
    }

    #[sqlx::test]
    async fn drain_takes_every_pending_event_in_batches(pool: PgPool) {
        let auth = Recorder::new("auth.UserPurged", "UserPurged", Behavior::Succeed);
        let events: Vec<EventEnvelope> = (0..45).map(|_| user_purged()).collect();
        let mut conn = pool.acquire().await.unwrap();
        outbox::enqueue_events(&mut conn, &events).await.unwrap();
        make_retry_due(&pool).await;

        dispatcher(&pool, std::slice::from_ref(&auth))
            .drain(&CancellationToken::new())
            .await;

        assert_eq!(auth.received().len(), 45);
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox.events")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 0);
    }

    #[sqlx::test]
    async fn run_delivers_on_notification_and_stops_on_shutdown(pool: PgPool) {
        let auth = Recorder::new("auth.UserPurged", "UserPurged", Behavior::Succeed);
        let shutdown = CancellationToken::new();
        let running =
            tokio::spawn(dispatcher(&pool, std::slice::from_ref(&auth)).run(shutdown.clone()));
        tokio::time::sleep(Duration::from_millis(200)).await;

        let id = publish(&pool, user_purged()).await;
        let delivered = tokio::time::timeout(Duration::from_secs(3), async {
            while auth.received().is_empty() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
        shutdown.cancel();

        assert!(delivered.is_ok());
        assert_eq!(auth.received(), vec![id]);
        assert!(
            tokio::time::timeout(Duration::from_secs(5), running)
                .await
                .is_ok()
        );
    }

    async fn woken_within(
        dispatcher: &Dispatcher,
        listener: &mut Option<PgListener>,
        wait: Duration,
    ) -> bool {
        tokio::time::timeout(wait, dispatcher.next_notification(listener))
            .await
            .unwrap_or(false)
    }

    #[sqlx::test]
    async fn a_dispatcher_wakes_for_its_own_events_and_for_a_notice_without_a_type(pool: PgPool) {
        let codes = Recorder::new(
            "notification.LoginCodeRequested",
            "LoginCodeRequested",
            Behavior::Succeed,
        );
        let codes = dispatcher(&pool, &[codes]);
        let mut listener = codes.listen().await;
        let (short, long) = (Duration::from_millis(300), Duration::from_secs(3));

        publish(&pool, user_purged()).await;
        assert!(!woken_within(&codes, &mut listener, short).await);
        publish(&pool, login_code_requested()).await;
        assert!(woken_within(&codes, &mut listener, long).await);
        requeue_failed(&pool, Some(Uuid::now_v7()), None)
            .await
            .unwrap();
        assert!(woken_within(&codes, &mut listener, long).await);
    }

    async fn first_received_by(subscriber: &Recorder) -> Vec<Uuid> {
        let _ = tokio::time::timeout(Duration::from_secs(3), async {
            while subscriber.received().is_empty() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
        subscriber.received()
    }

    #[sqlx::test]
    async fn a_code_does_not_wait_behind_the_other_messages(pool: PgPool) {
        let stuck = Recorder::new("notification.UserPurged", "UserPurged", Behavior::Hang);
        let codes = Recorder::new(
            "notification.LoginCodeRequested",
            "LoginCodeRequested",
            Behavior::Succeed,
        );
        let running = Dispatcher::codes_and_others(
            &pool,
            vec![
                Arc::clone(&stuck) as Arc<dyn EventSubscriber>,
                Arc::clone(&codes) as Arc<dyn EventSubscriber>,
            ],
        )
        .map(|dispatcher| tokio::spawn(dispatcher.run(CancellationToken::new())));

        let other = publish(&pool, user_purged()).await;
        assert_eq!(first_received_by(&stuck).await, vec![other]);
        let code = publish(&pool, login_code_requested()).await;

        assert_eq!(first_received_by(&codes).await, vec![code]);
        for dispatcher in running {
            dispatcher.abort();
        }
    }

    struct Flaky {
        name: &'static str,
        event_type: &'static str,
        failures_left: AtomicUsize,
        received: Mutex<Vec<Uuid>>,
    }

    impl Flaky {
        fn failing(name: &'static str, event_type: &'static str, times: usize) -> Arc<Self> {
            Arc::new(Self {
                name,
                event_type,
                failures_left: AtomicUsize::new(times),
                received: Mutex::new(Vec::new()),
            })
        }

        fn received(&self) -> Vec<Uuid> {
            self.received.lock().unwrap().clone()
        }
    }

    #[async_trait]
    impl EventSubscriber for Flaky {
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
            self.received.lock().unwrap().push(event.id);
            let mut left = self.failures_left.load(Ordering::SeqCst);
            let failed = loop {
                let Some(next) = left.checked_sub(1) else {
                    break false;
                };
                match self.failures_left.compare_exchange(
                    left,
                    next,
                    Ordering::SeqCst,
                    Ordering::SeqCst,
                ) {
                    Ok(_) => break true,
                    Err(actual) => left = actual,
                }
            };
            if failed {
                Err("smtp down".into())
            } else {
                Ok(())
            }
        }
    }

    async fn make_retry_due(pool: &PgPool) {
        sqlx::query("UPDATE outbox.events SET next_attempt_at = now() - interval '1 second'")
            .execute(pool)
            .await
            .unwrap();
    }

    async fn pending(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM outbox.events")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test]
    async fn delivers_events_in_the_order_they_were_published(pool: PgPool) {
        let auth = Recorder::new("auth.UserPurged", "UserPurged", Behavior::Succeed);
        let mut published = Vec::new();
        for _ in 0..5 {
            published.push(publish(&pool, user_purged()).await);
        }

        dispatcher(&pool, std::slice::from_ref(&auth))
            .dispatch_batch()
            .await
            .unwrap();

        assert_eq!(auth.received(), published);
    }

    #[sqlx::test]
    async fn a_retried_event_goes_to_every_subscriber_again_until_all_succeed(pool: PgPool) {
        let steady = Recorder::new("auth.UserPurged", "UserPurged", Behavior::Succeed);
        let flaky = Flaky::failing("notification.UserPurged", "UserPurged", 1);
        let id = publish(&pool, user_purged()).await;
        let dispatcher = Dispatcher::new(
            pool.clone(),
            vec![
                Arc::clone(&steady) as Arc<dyn EventSubscriber>,
                Arc::clone(&flaky) as Arc<dyn EventSubscriber>,
            ],
        );

        dispatcher.dispatch_batch().await.unwrap();
        assert_eq!(stored(&pool, id).await.unwrap().attempts, 1);
        make_retry_due(&pool).await;
        dispatcher.dispatch_batch().await.unwrap();

        assert_eq!(steady.received(), vec![id, id]);
        assert_eq!(flaky.received(), vec![id, id]);
        assert!(stored(&pool, id).await.is_none());
    }

    #[sqlx::test]
    async fn a_failed_event_waits_for_its_retry_time_before_it_is_delivered_again(pool: PgPool) {
        let flaky = Flaky::failing("notification.UserPurged", "UserPurged", 1);
        let id = publish(&pool, user_purged()).await;
        let dispatcher = Dispatcher::new(
            pool.clone(),
            vec![Arc::clone(&flaky) as Arc<dyn EventSubscriber>],
        );

        dispatcher.dispatch_batch().await.unwrap();
        let claimed_again = dispatcher.dispatch_batch().await.unwrap();

        assert_eq!(claimed_again, 0);
        assert_eq!(flaky.received(), vec![id]);
        assert!(stored(&pool, id).await.is_some());
    }

    #[sqlx::test]
    async fn drain_stops_after_the_current_batch_once_shutdown_was_requested(pool: PgPool) {
        let auth = Recorder::new("auth.UserPurged", "UserPurged", Behavior::Succeed);
        let events: Vec<EventEnvelope> = (0..45).map(|_| user_purged()).collect();
        let mut conn = pool.acquire().await.unwrap();
        outbox::enqueue_events(&mut conn, &events).await.unwrap();
        make_retry_due(&pool).await;
        let shutdown = CancellationToken::new();
        shutdown.cancel();

        dispatcher(&pool, std::slice::from_ref(&auth))
            .drain(&shutdown)
            .await;

        assert_eq!(auth.received().len(), 20);
        assert_eq!(pending(&pool).await, 25);
    }

    #[sqlx::test]
    async fn a_failed_event_is_not_delivered_until_it_is_requeued(pool: PgPool) {
        let auth = Recorder::new("auth.UserPurged", "UserPurged", Behavior::Succeed);
        let id = publish(&pool, user_purged()).await;
        sqlx::query("UPDATE outbox.events SET attempts = 10, failed_at = now() WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        let dispatcher = dispatcher(&pool, std::slice::from_ref(&auth));

        let before = dispatcher.dispatch_batch().await.unwrap();
        requeue_failed(&pool, Some(id), None).await.unwrap();
        let after = dispatcher.dispatch_batch().await.unwrap();

        assert_eq!(before, 0);
        assert_eq!(after, 1);
        assert_eq!(auth.received(), vec![id]);
        assert!(stored(&pool, id).await.is_none());
    }

    #[sqlx::test]
    async fn an_event_of_a_type_the_code_no_longer_has_waits_and_stops_nobody(pool: PgPool) {
        let retired = "PurchaseApprovalRequested";
        let auth = Recorder::new("auth.UserPurged", "UserPurged", Behavior::Succeed);
        let old = publish(
            &pool,
            EventEnvelope {
                event_type: retired.to_string(),
                ..user_purged()
            },
        )
        .await;
        let next = publish(&pool, user_purged()).await;
        let dispatcher = dispatcher(&pool, std::slice::from_ref(&auth));

        let waiting = requeue_failed(&pool, Some(old), Some(retired))
            .await
            .unwrap();
        dispatcher.dispatch_batch().await.unwrap();
        let untouched = stored(&pool, old).await.unwrap();
        sqlx::query("UPDATE outbox.events SET attempts = 10, failed_at = now() WHERE id = $1")
            .bind(old)
            .execute(&pool)
            .await
            .unwrap();
        let failed = requeue_failed(&pool, None, Some(retired)).await.unwrap();
        dispatcher.dispatch_batch().await.unwrap();
        let requeued = stored(&pool, old).await.unwrap();

        assert_eq!(auth.received(), [next]);
        assert_eq!((waiting, failed), (0, 1));
        assert_eq!((untouched.attempts, untouched.failed), (0, false));
        assert_eq!((requeued.attempts, requeued.failed), (0, false));
    }

    #[sqlx::test]
    async fn an_event_waits_in_the_outbox_until_a_subscriber_for_it_exists(pool: PgPool) {
        let other = Recorder::new("audit.PartnerPurged", "PartnerPurged", Behavior::Succeed);
        let late = Recorder::new("auth.UserPurged", "UserPurged", Behavior::Succeed);
        let id = publish(&pool, user_purged()).await;

        dispatcher(&pool, std::slice::from_ref(&other))
            .dispatch_batch()
            .await
            .unwrap();
        assert!(stored(&pool, id).await.is_some());
        dispatcher(&pool, std::slice::from_ref(&late))
            .dispatch_batch()
            .await
            .unwrap();

        assert_eq!(late.received(), vec![id]);
        assert!(stored(&pool, id).await.is_none());
    }

    #[sqlx::test]
    async fn a_sensitive_event_that_fails_for_good_stays_without_its_payload(pool: PgPool) {
        let notification = Recorder::new(
            "notification.LoginCodeRequested",
            "LoginCodeRequested",
            Behavior::Fail,
        );
        let id = publish(&pool, login_code_requested()).await;
        sqlx::query("UPDATE outbox.events SET attempts = 9 WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();

        dispatcher(&pool, std::slice::from_ref(&notification))
            .dispatch_batch()
            .await
            .unwrap();

        let (failed, payload): (bool, serde_json::Value) = sqlx::query_as(
            "SELECT failed_at IS NOT NULL, payload FROM outbox.events WHERE id = $1",
        )
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(failed);
        assert_eq!(payload, serde_json::json!({}));
        let requeued = requeue_failed(&pool, Some(id), None).await.unwrap();
        assert_eq!(requeued, 0);
    }

    #[sqlx::test]
    async fn events_of_several_types_are_each_delivered_to_their_own_subscribers(pool: PgPool) {
        let users = Recorder::new("auth.UserPurged", "UserPurged", Behavior::Succeed);
        let partners = Recorder::new("audit.PartnerPurged", "PartnerPurged", Behavior::Succeed);
        let user_event = publish(&pool, user_purged()).await;
        let partner_event = publish(&pool, partner_purged()).await;

        dispatcher(&pool, &[users.clone(), partners.clone()])
            .dispatch_batch()
            .await
            .unwrap();

        assert_eq!(users.received(), vec![user_event]);
        assert_eq!(partners.received(), vec![partner_event]);
        assert_eq!(pending(&pool).await, 0);
    }

    #[sqlx::test]
    async fn requeue_failed_puts_failed_events_back(pool: PgPool) {
        let id = publish(&pool, user_purged()).await;
        sqlx::query("UPDATE outbox.events SET attempts = 10, failed_at = now() WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();

        let requeued = requeue_failed(&pool, None, Some("UserPurged"))
            .await
            .unwrap();

        assert_eq!(requeued, 1);
        assert!(!stored(&pool, id).await.unwrap().failed);
    }

    async fn insert_unconfirmed_user(pool: &PgPool) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO party.users (id, name, email, phone, document, created_at)
             VALUES ($1, 'Ana', 'ana@example.com', '+5514999999999', '52998224725', now())",
        )
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test]
    async fn the_party_subscriber_confirms_the_user_and_the_event_leaves_the_outbox(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let user_id = insert_unconfirmed_user(&pool).await;
        let event = EventEnvelope::new(
            &Caller::system(None),
            &shared_kernel::events::UserConfirmed {
                user_id,
                channel: None,
            },
        );
        let occurred_at = event.occurred_at;
        let id = publish(&pool, event).await;

        let dispatched = Dispatcher::new(pool.clone(), party_subscribers(&pool))
            .dispatch_batch()
            .await
            .unwrap();

        assert_eq!(dispatched, 1);
        assert!(stored(&pool, id).await.is_none());
        let confirmed_at_the_event_time: Option<bool> =
            sqlx::query_scalar("SELECT confirmed_at = $2 FROM party.users WHERE id = $1")
                .bind(user_id)
                .bind(occurred_at)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(confirmed_at_the_event_time, Some(true));
    }

    #[sqlx::test]
    async fn a_second_user_confirmed_event_for_a_confirmed_user_changes_nothing(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let user_id = insert_unconfirmed_user(&pool).await;
        let event = EventEnvelope::new(
            &Caller::system(None),
            &shared_kernel::events::UserConfirmed {
                user_id,
                channel: None,
            },
        );
        let dispatcher = Dispatcher::new(pool.clone(), party_subscribers(&pool));

        publish(&pool, event.clone()).await;
        dispatcher.dispatch_batch().await.unwrap();
        let later = EventEnvelope::new(
            &Caller::system(None),
            &shared_kernel::events::UserConfirmed {
                user_id,
                channel: None,
            },
        );
        assert_ne!(later.id, event.id);
        publish(&pool, later).await;
        dispatcher.dispatch_batch().await.unwrap();

        let confirmed_at_the_first_event: Option<bool> =
            sqlx::query_scalar("SELECT confirmed_at = $2 FROM party.users WHERE id = $1")
                .bind(user_id)
                .bind(event.occurred_at)
                .fetch_one(&pool)
                .await
                .unwrap();
        let audits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE payload->'payload'->>'action' = 'party.user.confirm'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(confirmed_at_the_first_event, Some(true));
        assert_eq!(audits, 1);
    }

    #[sqlx::test]
    async fn party_events_without_a_subscriber_wait_in_the_outbox(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let id = publish(&pool, user_purged()).await;

        let dispatched = Dispatcher::new(pool.clone(), party_subscribers(&pool))
            .dispatch_batch()
            .await
            .unwrap();

        assert_eq!(dispatched, 0);
        assert_eq!(stored(&pool, id).await.unwrap().attempts, 0);
    }
}
