use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::RepositoryError;
use crate::events::{ActionPerformed, EventEnvelope};

pub async fn enqueue(
    conn: &mut PgConnection,
    action: &ActionPerformed,
    events: &[EventEnvelope],
) -> Result<(), RepositoryError> {
    let action = action.envelope();
    insert(conn, std::iter::once(&action).chain(events)).await
}

pub async fn enqueue_events(
    conn: &mut PgConnection,
    events: &[EventEnvelope],
) -> Result<(), RepositoryError> {
    if events.is_empty() {
        return Ok(());
    }

    insert(conn, events.iter()).await
}

pub async fn claim(
    conn: &mut PgConnection,
    event_types: &[String],
    limit: i64,
) -> Result<Vec<EventEnvelope>, RepositoryError> {
    if event_types.is_empty() {
        return Ok(Vec::new());
    }

    let rows: Vec<(Uuid, serde_json::Value, i32)> = sqlx::query_as(
        "SELECT id, payload, attempts FROM outbox.events
         WHERE failed_at IS NULL AND next_attempt_at <= now() AND event_type = ANY($1)
         ORDER BY created_at, id
         LIMIT $2
         FOR UPDATE SKIP LOCKED",
    )
    .bind(event_types)
    .bind(limit)
    .fetch_all(&mut *conn)
    .await?;

    let mut envelopes = Vec::with_capacity(rows.len());
    for (id, payload, attempts) in rows {
        match serde_json::from_value::<EventEnvelope>(payload) {
            Ok(envelope) => envelopes.push(EventEnvelope {
                attempts,
                ..envelope
            }),
            Err(_) => retry(conn, id, "the stored envelope could not be decoded").await?,
        }
    }

    Ok(envelopes)
}

pub async fn delete(conn: &mut PgConnection, id: Uuid) -> Result<(), RepositoryError> {
    sqlx::query("DELETE FROM outbox.events WHERE id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub async fn retry(conn: &mut PgConnection, id: Uuid, error: &str) -> Result<(), RepositoryError> {
    sqlx::query(
        "UPDATE outbox.events SET
           attempts        = attempts + 1,
           last_error      = $2,
           next_attempt_at = now() + LEAST(power(2, attempts) * interval '5 seconds', interval '1 hour'),
           failed_at       = CASE WHEN attempts + 1 >= 10 THEN now() END,
           payload         = CASE WHEN attempts + 1 >= 10 AND sensitive THEN '{}'::jsonb ELSE payload END
         WHERE id = $1",
    )
    .bind(id)
    .bind(error)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub async fn requeue(
    conn: &mut PgConnection,
    id: Option<Uuid>,
    event_type: Option<&str>,
) -> Result<u64, RepositoryError> {
    if id.is_none() && event_type.is_none() {
        return Ok(0);
    }

    let result = sqlx::query(
        "UPDATE outbox.events SET
           attempts        = 0,
           last_error      = NULL,
           failed_at       = NULL,
           next_attempt_at = now()
         WHERE failed_at IS NOT NULL AND NOT sensitive
           AND ($1::uuid IS NULL OR id = $1)
           AND ($2::text IS NULL OR event_type = $2)",
    )
    .bind(id)
    .bind(event_type)
    .execute(&mut *conn)
    .await?;

    notify(conn, &[""]).await?;
    Ok(result.rows_affected())
}

/// Deletes the events of a purged company that nobody will deliver: the ones that failed for good
/// and the ones of a type outside `delivered_types`, the types that have a subscriber. The failed
/// ones of `kept_types` go back to the queue instead, a change record without its `before` and
/// `after`. Answers how many it deleted of each type.
pub async fn purge_company(
    conn: &mut PgConnection,
    company_id: Uuid,
    delivered_types: &[String],
    kept_types: &[&str],
) -> Result<Vec<(String, i64)>, RepositoryError> {
    let requeued = sqlx::query(
        "UPDATE outbox.events SET
           attempts        = 0,
           last_error      = NULL,
           failed_at       = NULL,
           next_attempt_at = now(),
           payload         = payload #- '{payload,before}' #- '{payload,after}'
         WHERE payload -> 'payload' ->> 'company_id' = $1::text
           AND failed_at IS NOT NULL AND event_type = ANY($2)",
    )
    .bind(company_id)
    .bind(kept_types)
    .execute(&mut *conn)
    .await?;
    let deleted = sqlx::query_as(
        "WITH deleted AS (
           DELETE FROM outbox.events
           WHERE payload -> 'payload' ->> 'company_id' = $1::text
             AND (failed_at IS NOT NULL OR event_type <> ALL($2))
           RETURNING event_type
         )
         SELECT event_type, count(*) FROM deleted GROUP BY event_type ORDER BY event_type",
    )
    .bind(company_id)
    .bind(delivered_types)
    .fetch_all(&mut *conn)
    .await?;
    if requeued.rows_affected() > 0 {
        notify(conn, &[""]).await?;
    }
    Ok(deleted)
}

async fn insert<'a>(
    conn: &mut PgConnection,
    envelopes: impl Iterator<Item = &'a EventEnvelope>,
) -> Result<(), RepositoryError> {
    let mut ids = Vec::new();
    let mut event_types = Vec::new();
    let mut payloads = Vec::new();
    let mut sensitive = Vec::new();

    for envelope in envelopes {
        ids.push(envelope.id);
        event_types.push(envelope.event_type.as_str());
        payloads.push(
            serde_json::to_value(envelope)
                .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?,
        );
        sensitive.push(envelope.sensitive);
    }

    sqlx::query(
        "INSERT INTO outbox.events (id, event_type, payload, sensitive)
         SELECT * FROM UNNEST($1::uuid[], $2::text[], $3::jsonb[], $4::boolean[])",
    )
    .bind(&ids)
    .bind(&event_types)
    .bind(&payloads)
    .bind(&sensitive)
    .execute(&mut *conn)
    .await?;
    notify(conn, &event_types).await
}

/// Wakes the dispatchers that deliver these types on commit; an empty text wakes all of them.
async fn notify(conn: &mut PgConnection, event_types: &[&str]) -> Result<(), RepositoryError> {
    sqlx::query("SELECT pg_notify('outbox', event_type) FROM UNNEST($1::text[]) AS event_type")
        .bind(event_types)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use sqlx::postgres::PgListener;
    use sqlx::{Acquire, PgPool};

    use super::*;
    use crate::actor::{Actor, Caller};
    use crate::events::{LoginCodeRequested, PartnerPurged, UserPurged, UserRegistered};
    use crate::postgres::create_outbox;
    use crate::value_objects::{Channel, LoginCodePurpose};

    #[derive(Debug, sqlx::FromRow)]
    struct Row {
        event_type: String,
        payload: serde_json::Value,
        sensitive: bool,
        attempts: i32,
        last_error: Option<String>,
        failed: bool,
        delay_seconds: f64,
    }

    async fn row(pool: &PgPool, id: Uuid) -> Option<Row> {
        sqlx::query_as(
            "SELECT event_type, payload, sensitive, attempts, last_error,
                    failed_at IS NOT NULL AS failed,
                    EXTRACT(EPOCH FROM next_attempt_at - now())::float8 AS delay_seconds
             FROM outbox.events WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(pool)
        .await
        .unwrap()
    }

    async fn count(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM outbox.events")
            .fetch_one(pool)
            .await
            .unwrap()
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
        EventEnvelope::new(
            &Caller::system(None),
            &LoginCodeRequested {
                user_id: Uuid::now_v7(),
                purpose: LoginCodePurpose::Login,
                channel: Channel::Email,
                destination: "maria@example.com".to_string(),
                code: "123456".to_string(),
                expires_at: Utc::now(),
            },
        )
    }

    async fn store(pool: &PgPool, events: &[EventEnvelope]) {
        let mut conn = pool.acquire().await.unwrap();
        enqueue_events(&mut conn, events).await.unwrap();
    }

    async fn set_attempts(pool: &PgPool, id: Uuid, attempts: i32) {
        sqlx::query("UPDATE outbox.events SET attempts = $2 WHERE id = $1")
            .bind(id)
            .bind(attempts)
            .execute(pool)
            .await
            .unwrap();
    }

    async fn fail(pool: &PgPool, id: Uuid) {
        sqlx::query("UPDATE outbox.events SET attempts = 10, failed_at = now(), last_error = 'boom' WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await
            .unwrap();
    }

    fn types(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[sqlx::test(migrations = false)]
    async fn enqueue_writes_the_action_and_the_events(pool: PgPool) {
        create_outbox(&pool).await;
        let action = ActionPerformed::new(
            &Caller::system(None),
            "party.partner.purge",
            "partner",
            Uuid::now_v7(),
        );
        let event = partner_purged();

        let mut conn = pool.acquire().await.unwrap();
        enqueue(&mut conn, &action, std::slice::from_ref(&event))
            .await
            .unwrap();

        let stored_event = row(&pool, event.id).await.unwrap();
        assert_eq!(stored_event.event_type, "PartnerPurged");
        assert_eq!(stored_event.payload, serde_json::to_value(&event).unwrap());
        let stored_action: Vec<serde_json::Value> = sqlx::query_scalar(
            "SELECT payload FROM outbox.events WHERE event_type = 'ActionPerformed'",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(stored_action.len(), 1);
        let envelope: EventEnvelope = serde_json::from_value(stored_action[0].clone()).unwrap();
        assert_eq!(envelope.decode::<ActionPerformed>().unwrap(), action);
    }

    #[sqlx::test(migrations = false)]
    async fn enqueue_events_writes_every_event_pending(pool: PgPool) {
        create_outbox(&pool).await;
        let first = user_purged();
        let second = login_code_requested();

        store(&pool, &[first.clone(), second.clone()]).await;

        let first_row = row(&pool, first.id).await.unwrap();
        assert!(!first_row.sensitive);
        assert_eq!(first_row.attempts, 0);
        assert!(!first_row.failed);
        assert!(row(&pool, second.id).await.unwrap().sensitive);
    }

    #[sqlx::test(migrations = false)]
    async fn enqueue_events_without_events_writes_nothing(pool: PgPool) {
        create_outbox(&pool).await;

        store(&pool, &[]).await;

        assert_eq!(count(&pool).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn enqueue_writes_nothing_when_the_transaction_rolls_back(pool: PgPool) {
        create_outbox(&pool).await;

        let mut tx = pool.begin().await.unwrap();
        enqueue_events(&mut tx, &[user_purged()]).await.unwrap();
        tx.rollback().await.unwrap();

        assert_eq!(count(&pool).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn enqueue_notifies_the_outbox_channel_on_commit(pool: PgPool) {
        create_outbox(&pool).await;
        let mut listener = PgListener::connect_with(&pool).await.unwrap();
        listener.listen("outbox").await.unwrap();

        let mut tx = pool.begin().await.unwrap();
        enqueue_events(&mut tx, &[user_purged()]).await.unwrap();
        let before_commit =
            tokio::time::timeout(std::time::Duration::from_millis(200), listener.recv()).await;
        assert!(before_commit.is_err());
        tx.commit().await.unwrap();

        let notification = tokio::time::timeout(std::time::Duration::from_secs(5), listener.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(notification.channel(), "outbox");
        assert_eq!(notification.payload(), "UserPurged");
    }

    fn purge_action() -> ActionPerformed {
        ActionPerformed::new(
            &Caller::system(None),
            "party.partner.purge",
            "partner",
            Uuid::now_v7(),
        )
    }

    async fn notified_within(listener: &mut PgListener, seconds: u64) -> Option<String> {
        tokio::time::timeout(std::time::Duration::from_secs(seconds), listener.recv())
            .await
            .ok()?
            .ok()
            .map(|notification| notification.payload().to_string())
    }

    #[sqlx::test(migrations = false)]
    async fn enqueue_without_events_writes_only_the_action(pool: PgPool) {
        create_outbox(&pool).await;

        let mut conn = pool.acquire().await.unwrap();
        enqueue(&mut conn, &purge_action(), &[]).await.unwrap();

        assert_eq!(count(&pool).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn enqueue_with_an_action_writes_nothing_when_the_transaction_rolls_back(pool: PgPool) {
        create_outbox(&pool).await;

        let mut tx = pool.begin().await.unwrap();
        enqueue(&mut tx, &purge_action(), &[partner_purged(), user_purged()])
            .await
            .unwrap();
        tx.rollback().await.unwrap();

        assert_eq!(count(&pool).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn enqueue_notifies_the_outbox_channel_only_on_commit(pool: PgPool) {
        create_outbox(&pool).await;
        let mut listener = PgListener::connect_with(&pool).await.unwrap();
        listener.listen("outbox").await.unwrap();

        let mut tx = pool.begin().await.unwrap();
        enqueue(&mut tx, &purge_action(), &[partner_purged()])
            .await
            .unwrap();
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(200), listener.recv())
                .await
                .is_err()
        );
        tx.commit().await.unwrap();

        let mut woken = [
            notified_within(&mut listener, 5).await,
            notified_within(&mut listener, 5).await,
        ];
        woken.sort();
        assert_eq!(
            woken,
            ["ActionPerformed", "PartnerPurged"].map(|event_type| Some(event_type.to_string()))
        );
    }

    #[sqlx::test(migrations = false)]
    async fn enqueue_writes_nothing_when_an_event_id_was_already_stored(pool: PgPool) {
        create_outbox(&pool).await;
        let event = user_purged();
        store(&pool, std::slice::from_ref(&event)).await;

        let mut conn = pool.acquire().await.unwrap();
        let result = enqueue(
            &mut conn,
            &purge_action(),
            &[partner_purged(), event.clone()],
        )
        .await;

        assert!(matches!(result, Err(RepositoryError::Conflict(_))));
        assert_eq!(count(&pool).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn requeue_notifies_the_outbox_channel(pool: PgPool) {
        create_outbox(&pool).await;
        let event = user_purged();
        store(&pool, std::slice::from_ref(&event)).await;
        fail(&pool, event.id).await;
        let mut listener = PgListener::connect_with(&pool).await.unwrap();
        listener.listen("outbox").await.unwrap();

        let mut conn = pool.acquire().await.unwrap();
        requeue(&mut conn, Some(event.id), None).await.unwrap();

        assert_eq!(notified_within(&mut listener, 5).await, Some(String::new()));
    }

    #[sqlx::test(migrations = false)]
    async fn claim_ignores_events_of_types_nobody_asked_for(pool: PgPool) {
        create_outbox(&pool).await;
        store(&pool, &[partner_purged(), login_code_requested()]).await;

        let mut conn = pool.acquire().await.unwrap();
        let claimed = claim(&mut conn, &types(&["UserPurged"]), 20).await.unwrap();

        assert!(claimed.is_empty());
        assert_eq!(count(&pool).await, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn claim_returns_a_sensitive_event_with_its_payload_intact(pool: PgPool) {
        create_outbox(&pool).await;
        let event = login_code_requested();
        store(&pool, std::slice::from_ref(&event)).await;

        let mut conn = pool.acquire().await.unwrap();
        let claimed = claim(&mut conn, &types(&["LoginCodeRequested"]), 20)
            .await
            .unwrap();

        assert_eq!(claimed, vec![event]);
        assert!(claimed[0].sensitive);
    }

    #[sqlx::test(migrations = false)]
    async fn claim_returns_a_user_registered_stored_before_the_email_became_optional(pool: PgPool) {
        create_outbox(&pool).await;
        let id = Uuid::now_v7();
        let user_id = Uuid::now_v7();
        let stored = serde_json::json!({
            "id": id,
            "event_type": "UserRegistered",
            "occurred_at": "2026-10-14T19:00:00Z",
            "request_id": null,
            "actor": { "kind": "anonymous" },
            "sensitive": false,
            "payload": {
                "user_id": user_id,
                "email": "maria@example.com",
                "phone": "+5514999999999",
                "confirmation_channel": "email",
            },
        });
        sqlx::query(
            "INSERT INTO outbox.events (id, event_type, payload) VALUES ($1, 'UserRegistered', $2)",
        )
        .bind(id)
        .bind(stored)
        .execute(&pool)
        .await
        .unwrap();

        let mut conn = pool.acquire().await.unwrap();
        let claimed = claim(&mut conn, &types(&["UserRegistered"]), 20)
            .await
            .unwrap();

        assert_eq!(claimed.len(), 1);
        assert_eq!(
            claimed[0].decode::<UserRegistered>().unwrap(),
            UserRegistered {
                user_id,
                email: Some("maria@example.com".to_string()),
                phone: "+5514999999999".to_string(),
                confirmation_channel: Channel::Email,
            }
        );
        assert_eq!(row(&pool, id).await.unwrap().attempts, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn claim_takes_an_event_again_once_its_retry_time_has_come_and_counts_its_tries(
        pool: PgPool,
    ) {
        create_outbox(&pool).await;
        let event = user_purged();
        store(&pool, std::slice::from_ref(&event)).await;
        let mut conn = pool.acquire().await.unwrap();
        retry(&mut conn, event.id, "boom").await.unwrap();
        assert!(
            claim(&mut conn, &types(&["UserPurged"]), 20)
                .await
                .unwrap()
                .is_empty()
        );

        sqlx::query("UPDATE outbox.events SET next_attempt_at = now() - interval '1 second'")
            .execute(&pool)
            .await
            .unwrap();
        let claimed = claim(&mut conn, &types(&["UserPurged"]), 20).await.unwrap();

        assert_eq!(
            claimed,
            vec![EventEnvelope {
                attempts: 1,
                ..event
            }]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn retry_backoff_is_capped_at_one_hour(pool: PgPool) {
        create_outbox(&pool).await;
        let event = user_purged();
        store(&pool, std::slice::from_ref(&event)).await;
        set_attempts(&pool, event.id, 12).await;

        let mut conn = pool.acquire().await.unwrap();
        retry(&mut conn, event.id, "boom").await.unwrap();

        let stored = row(&pool, event.id).await.unwrap();
        assert!((3599.0..=3600.0).contains(&stored.delay_seconds));
    }

    #[sqlx::test(migrations = false)]
    async fn retry_only_touches_the_given_event(pool: PgPool) {
        create_outbox(&pool).await;
        let target = user_purged();
        let other = user_purged();
        store(&pool, &[target.clone(), other.clone()]).await;

        let mut conn = pool.acquire().await.unwrap();
        retry(&mut conn, target.id, "boom").await.unwrap();

        assert_eq!(row(&pool, target.id).await.unwrap().attempts, 1);
        let untouched = row(&pool, other.id).await.unwrap();
        assert_eq!(untouched.attempts, 0);
        assert_eq!(untouched.last_error, None);
    }

    #[sqlx::test(migrations = false)]
    async fn delete_only_removes_the_given_event(pool: PgPool) {
        create_outbox(&pool).await;
        let target = user_purged();
        let other = user_purged();
        store(&pool, &[target.clone(), other.clone()]).await;

        let mut conn = pool.acquire().await.unwrap();
        delete(&mut conn, target.id).await.unwrap();

        assert!(row(&pool, target.id).await.is_none());
        assert!(row(&pool, other.id).await.is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn claim_returns_pending_events_of_the_given_types_in_order(pool: PgPool) {
        create_outbox(&pool).await;
        let first = user_purged();
        let second = user_purged();
        let other = partner_purged();
        store(&pool, &[first.clone(), other, second.clone()]).await;

        let mut conn = pool.acquire().await.unwrap();
        let claimed = claim(&mut conn, &types(&["UserPurged"]), 20).await.unwrap();

        assert_eq!(claimed, vec![first, second]);
    }

    #[sqlx::test(migrations = false)]
    async fn claim_respects_the_limit(pool: PgPool) {
        create_outbox(&pool).await;
        store(&pool, &[user_purged(), user_purged(), user_purged()]).await;

        let mut conn = pool.acquire().await.unwrap();
        let claimed = claim(&mut conn, &types(&["UserPurged"]), 2).await.unwrap();

        assert_eq!(claimed.len(), 2);
    }

    #[sqlx::test(migrations = false)]
    async fn claim_without_types_returns_nothing(pool: PgPool) {
        create_outbox(&pool).await;
        store(&pool, &[user_purged()]).await;

        let mut conn = pool.acquire().await.unwrap();

        assert!(claim(&mut conn, &[], 20).await.unwrap().is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn claim_skips_failed_and_scheduled_events(pool: PgPool) {
        create_outbox(&pool).await;
        let failed = user_purged();
        let scheduled = user_purged();
        store(&pool, &[failed.clone(), scheduled.clone()]).await;
        fail(&pool, failed.id).await;
        let mut conn = pool.acquire().await.unwrap();
        retry(&mut conn, scheduled.id, "boom").await.unwrap();

        let claimed = claim(&mut conn, &types(&["UserPurged"]), 20).await.unwrap();

        assert!(claimed.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn claim_skips_events_locked_by_another_transaction(pool: PgPool) {
        create_outbox(&pool).await;
        let first = user_purged();
        let second = user_purged();
        store(&pool, &[first.clone(), second.clone()]).await;

        let mut holder = pool.begin().await.unwrap();
        let held = claim(&mut holder, &types(&["UserPurged"]), 1)
            .await
            .unwrap();
        let mut other = pool.begin().await.unwrap();
        let taken = claim(&mut other, &types(&["UserPurged"]), 20)
            .await
            .unwrap();

        assert_eq!(held, vec![first]);
        assert_eq!(taken, vec![second]);
    }

    #[sqlx::test(migrations = false)]
    async fn claim_schedules_a_retry_for_an_envelope_it_cannot_decode(pool: PgPool) {
        create_outbox(&pool).await;
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO outbox.events (id, event_type, payload) VALUES ($1, 'UserPurged', '{\"broken\": true}')",
        )
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();

        let mut tx = pool.begin().await.unwrap();
        let claimed = claim(&mut tx, &types(&["UserPurged"]), 20).await.unwrap();
        tx.commit().await.unwrap();

        assert!(claimed.is_empty());
        let stored = row(&pool, id).await.unwrap();
        assert_eq!(stored.attempts, 1);
        assert!(stored.last_error.is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn delete_removes_the_event(pool: PgPool) {
        create_outbox(&pool).await;
        let event = user_purged();
        store(&pool, std::slice::from_ref(&event)).await;

        let mut conn = pool.acquire().await.unwrap();
        delete(&mut conn, event.id).await.unwrap();

        assert!(row(&pool, event.id).await.is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn retry_records_the_error_and_backs_off_exponentially(pool: PgPool) {
        create_outbox(&pool).await;
        let event = user_purged();
        store(&pool, std::slice::from_ref(&event)).await;
        let mut conn = pool.acquire().await.unwrap();

        retry(&mut conn, event.id, "smtp down").await.unwrap();
        let first = row(&pool, event.id).await.unwrap();
        set_attempts(&pool, event.id, 3).await;
        retry(&mut conn, event.id, "smtp down").await.unwrap();
        let fourth = row(&pool, event.id).await.unwrap();

        assert_eq!(first.attempts, 1);
        assert_eq!(first.last_error.as_deref(), Some("smtp down"));
        assert!(!first.failed);
        assert!((4.0..=5.0).contains(&first.delay_seconds));
        assert_eq!(fourth.attempts, 4);
        assert!((39.0..=40.0).contains(&fourth.delay_seconds));
    }

    #[sqlx::test(migrations = false)]
    async fn retry_keeps_the_ninth_attempt_pending(pool: PgPool) {
        create_outbox(&pool).await;
        let event = user_purged();
        store(&pool, std::slice::from_ref(&event)).await;
        set_attempts(&pool, event.id, 8).await;

        let mut conn = pool.acquire().await.unwrap();
        retry(&mut conn, event.id, "boom").await.unwrap();

        let stored = row(&pool, event.id).await.unwrap();
        assert_eq!(stored.attempts, 9);
        assert!(!stored.failed);
        assert!((1279.0..=1280.0).contains(&stored.delay_seconds));
    }

    #[sqlx::test(migrations = false)]
    async fn retry_marks_the_event_failed_on_the_tenth_attempt(pool: PgPool) {
        create_outbox(&pool).await;
        let event = user_purged();
        store(&pool, std::slice::from_ref(&event)).await;
        set_attempts(&pool, event.id, 9).await;

        let mut conn = pool.acquire().await.unwrap();
        retry(&mut conn, event.id, "boom").await.unwrap();

        let stored = row(&pool, event.id).await.unwrap();
        assert_eq!(stored.attempts, 10);
        assert!(stored.failed);
        assert_eq!(stored.payload, serde_json::to_value(&event).unwrap());
    }

    #[sqlx::test(migrations = false)]
    async fn retry_clears_the_payload_of_a_sensitive_event_that_fails_for_good(pool: PgPool) {
        create_outbox(&pool).await;
        let event = login_code_requested();
        store(&pool, std::slice::from_ref(&event)).await;
        set_attempts(&pool, event.id, 9).await;

        let mut conn = pool.acquire().await.unwrap();
        retry(&mut conn, event.id, "boom").await.unwrap();

        let stored = row(&pool, event.id).await.unwrap();
        assert!(stored.failed);
        assert_eq!(stored.payload, serde_json::json!({}));
    }

    #[sqlx::test(migrations = false)]
    async fn retry_keeps_the_payload_of_a_sensitive_event_before_the_tenth_attempt(pool: PgPool) {
        create_outbox(&pool).await;
        let event = login_code_requested();
        store(&pool, std::slice::from_ref(&event)).await;

        let mut conn = pool.acquire().await.unwrap();
        retry(&mut conn, event.id, "boom").await.unwrap();

        let stored = row(&pool, event.id).await.unwrap();
        assert_eq!(stored.payload, serde_json::to_value(&event).unwrap());
    }

    #[sqlx::test(migrations = false)]
    async fn requeue_by_id_puts_one_failed_event_back(pool: PgPool) {
        create_outbox(&pool).await;
        let target = user_purged();
        let other = user_purged();
        store(&pool, &[target.clone(), other.clone()]).await;
        fail(&pool, target.id).await;
        fail(&pool, other.id).await;

        let mut conn = pool.acquire().await.unwrap();
        let requeued = requeue(&mut conn, Some(target.id), None).await.unwrap();

        assert_eq!(requeued, 1);
        let stored = row(&pool, target.id).await.unwrap();
        assert!(!stored.failed);
        assert_eq!(stored.attempts, 0);
        assert_eq!(stored.last_error, None);
        assert!(stored.delay_seconds <= 0.0);
        assert!(row(&pool, other.id).await.unwrap().failed);
    }

    #[sqlx::test(migrations = false)]
    async fn requeue_by_type_puts_every_failed_event_of_the_type_back(pool: PgPool) {
        create_outbox(&pool).await;
        let first = user_purged();
        let second = user_purged();
        let other = partner_purged();
        store(&pool, &[first.clone(), second.clone(), other.clone()]).await;
        for id in [first.id, second.id, other.id] {
            fail(&pool, id).await;
        }

        let mut conn = pool.acquire().await.unwrap();
        let requeued = requeue(&mut conn, None, Some("UserPurged")).await.unwrap();

        assert_eq!(requeued, 2);
        assert!(row(&pool, other.id).await.unwrap().failed);
    }

    #[sqlx::test(migrations = false)]
    async fn requeue_by_id_and_type_needs_both_to_match(pool: PgPool) {
        create_outbox(&pool).await;
        let event = user_purged();
        store(&pool, std::slice::from_ref(&event)).await;
        fail(&pool, event.id).await;

        let mut conn = pool.acquire().await.unwrap();

        assert_eq!(
            requeue(&mut conn, Some(event.id), Some("PartnerPurged"))
                .await
                .unwrap(),
            0
        );
        assert_eq!(
            requeue(&mut conn, Some(event.id), Some("UserPurged"))
                .await
                .unwrap(),
            1
        );
    }

    #[sqlx::test(migrations = false)]
    async fn requeue_never_puts_a_sensitive_event_back(pool: PgPool) {
        create_outbox(&pool).await;
        let event = login_code_requested();
        store(&pool, std::slice::from_ref(&event)).await;
        fail(&pool, event.id).await;

        let mut conn = pool.acquire().await.unwrap();
        let requeued = requeue(&mut conn, Some(event.id), None).await.unwrap();

        assert_eq!(requeued, 0);
        assert!(row(&pool, event.id).await.unwrap().failed);
    }

    #[sqlx::test(migrations = false)]
    async fn requeue_ignores_events_that_have_not_failed(pool: PgPool) {
        create_outbox(&pool).await;
        let event = user_purged();
        store(&pool, std::slice::from_ref(&event)).await;
        set_attempts(&pool, event.id, 4).await;

        let mut conn = pool.acquire().await.unwrap();
        let requeued = requeue(&mut conn, None, Some("UserPurged")).await.unwrap();

        assert_eq!(requeued, 0);
        assert_eq!(row(&pool, event.id).await.unwrap().attempts, 4);
    }

    #[sqlx::test(migrations = false)]
    async fn requeue_without_id_or_type_does_nothing(pool: PgPool) {
        create_outbox(&pool).await;
        let event = user_purged();
        store(&pool, std::slice::from_ref(&event)).await;
        fail(&pool, event.id).await;

        let mut conn = pool.acquire().await.unwrap();
        let requeued = requeue(&mut conn, None, None).await.unwrap();

        assert_eq!(requeued, 0);
        assert!(row(&pool, event.id).await.unwrap().failed);
    }

    #[sqlx::test(migrations = false)]
    async fn purge_company_deletes_only_what_nobody_will_deliver(pool: PgPool) {
        create_outbox(&pool).await;
        let company_id = Uuid::now_v7();
        let heard = |company_id: Uuid| {
            EventEnvelope::new(
                &Caller::system(None),
                &PartnerPurged {
                    partner_id: Uuid::now_v7(),
                    company_id,
                },
            )
        };
        let unheard = |company_id: Uuid| EventEnvelope {
            event_type: "Retired".to_string(),
            ..heard(company_id)
        };
        let waiting = heard(company_id);
        let gone = [heard(company_id), unheard(company_id)];
        let others = [
            heard(Uuid::now_v7()),
            unheard(Uuid::now_v7()),
            user_purged(),
        ];
        store(&pool, std::slice::from_ref(&waiting)).await;
        store(&pool, &gone).await;
        store(&pool, &others).await;
        for failed in [&gone[0], &others[0], &others[2]] {
            fail(&pool, failed.id).await;
        }

        let mut conn = pool.acquire().await.unwrap();
        let delivered = types(&["PartnerPurged"]);
        let first = purge_company(&mut conn, company_id, &delivered, &[])
            .await
            .unwrap();
        let again = purge_company(&mut conn, company_id, &delivered, &[])
            .await
            .unwrap();

        let one_of_each = ["PartnerPurged", "Retired"].map(|name| (name.to_string(), 1));
        assert_eq!(first, one_of_each);
        assert!(again.is_empty());
        for event in &gone {
            assert!(row(&pool, event.id).await.is_none(), "{event:?}");
        }
        for event in others.iter().chain([&waiting]) {
            assert!(row(&pool, event.id).await.is_some(), "{event:?}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn purge_company_puts_the_failed_events_of_the_kept_types_back_in_the_queue(
        pool: PgPool,
    ) {
        create_outbox(&pool).await;
        let company_id = Uuid::now_v7();
        let [own, other] = [company_id, Uuid::now_v7()].map(|company_id| {
            let action = ActionPerformed::new(
                &Actor::system(None, company_id),
                "party.partner.update",
                "partner",
                Uuid::now_v7(),
            )
            .before(serde_json::json!({ "name": "João" }))
            .after(serde_json::json!({ "name": "José" }));
            EventEnvelope::new(&Caller::system(None), &action)
        });
        store(&pool, &[own.clone(), other.clone()]).await;
        fail(&pool, own.id).await;
        fail(&pool, other.id).await;

        let mut conn = pool.acquire().await.unwrap();
        let kept = "ActionPerformed";
        let deleted = purge_company(&mut conn, company_id, &types(&[kept]), &[kept])
            .await
            .unwrap();

        assert!(deleted.is_empty());
        let queued = row(&pool, own.id).await.unwrap();
        assert_eq!(
            (queued.failed, queued.attempts, queued.last_error),
            (false, 0, None)
        );
        assert!(queued.delay_seconds <= 0.0);
        let queued: EventEnvelope = serde_json::from_value(queued.payload).unwrap();
        assert_eq!(
            queued.decode::<ActionPerformed>().unwrap(),
            ActionPerformed {
                before: None,
                after: None,
                ..own.decode().unwrap()
            }
        );
        let other = row(&pool, other.id).await.unwrap();
        assert!(other.failed);
        assert_eq!(other.payload["payload"]["after"]["name"], "José");
    }

    #[sqlx::test(migrations = false)]
    async fn enqueue_inside_a_transaction_is_visible_after_commit(pool: PgPool) {
        create_outbox(&pool).await;
        let mut conn = pool.acquire().await.unwrap();
        let mut tx = conn.begin().await.unwrap();

        enqueue_events(&mut tx, &[user_purged()]).await.unwrap();
        tx.commit().await.unwrap();

        assert_eq!(count(&pool).await, 1);
    }
}
