use sqlx::PgConnection;
use sqlx::types::Json;
use uuid::Uuid;

use super::repository_error;
use crate::error::RepositoryError;
use crate::events::{ActionPerformed, EventEnvelope};

pub async fn enqueue(
    conn: &mut PgConnection,
    action: &ActionPerformed,
    events: &[EventEnvelope],
) -> Result<(), RepositoryError> {
    let audit = action.envelope();
    insert(conn, std::iter::once(&audit).chain(events)).await?;
    notify(conn).await
}

pub async fn enqueue_events(
    conn: &mut PgConnection,
    events: &[EventEnvelope],
) -> Result<(), RepositoryError> {
    if events.is_empty() {
        return Ok(());
    }
    insert(conn, events.iter()).await?;
    notify(conn).await
}

pub async fn claim(
    conn: &mut PgConnection,
    event_types: &[String],
    limit: i64,
) -> Result<Vec<EventEnvelope>, RepositoryError> {
    let rows: Vec<Json<EventEnvelope>> = sqlx::query_scalar(
        "SELECT payload FROM outbox.events \
         WHERE failed_at IS NULL AND next_attempt_at <= now() AND event_type = ANY($1) \
         ORDER BY created_at, id \
         LIMIT $2 \
         FOR UPDATE SKIP LOCKED",
    )
    .bind(event_types)
    .bind(limit)
    .fetch_all(&mut *conn)
    .await
    .map_err(repository_error)?;

    Ok(rows.into_iter().map(|Json(envelope)| envelope).collect())
}

pub async fn delete(conn: &mut PgConnection, id: Uuid) -> Result<(), RepositoryError> {
    sqlx::query("DELETE FROM outbox.events WHERE id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(repository_error)?;
    Ok(())
}

pub async fn retry(conn: &mut PgConnection, id: Uuid, error: &str) -> Result<(), RepositoryError> {
    sqlx::query(
        "UPDATE outbox.events SET \
           attempts        = attempts + 1, \
           last_error      = $2, \
           next_attempt_at = now() + LEAST(power(2, attempts) * interval '5 seconds', interval '1 hour'), \
           failed_at       = CASE WHEN attempts + 1 >= 10 THEN now() END, \
           payload         = CASE WHEN attempts + 1 >= 10 AND sensitive THEN '{}'::jsonb ELSE payload END \
         WHERE id = $1",
    )
    .bind(id)
    .bind(error)
    .execute(&mut *conn)
    .await
    .map_err(repository_error)?;
    Ok(())
}

pub async fn requeue(
    conn: &mut PgConnection,
    id: Option<Uuid>,
    event_type: Option<&str>,
) -> Result<u64, RepositoryError> {
    let result = sqlx::query(
        "UPDATE outbox.events SET \
           attempts        = 0, \
           last_error      = NULL, \
           failed_at       = NULL, \
           next_attempt_at = now() \
         WHERE failed_at IS NOT NULL AND NOT sensitive \
           AND ($1::uuid IS NULL OR id = $1) \
           AND ($2::text IS NULL OR event_type = $2)",
    )
    .bind(id)
    .bind(event_type)
    .execute(&mut *conn)
    .await
    .map_err(repository_error)?;
    notify(conn).await?;
    Ok(result.rows_affected())
}

async fn insert<'a>(
    conn: &mut PgConnection,
    events: impl Iterator<Item = &'a EventEnvelope>,
) -> Result<(), RepositoryError> {
    let mut ids = Vec::new();
    let mut types = Vec::new();
    let mut payloads = Vec::new();
    let mut sensitive = Vec::new();
    for envelope in events {
        let payload = serde_json::to_value(envelope)
            .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?;
        ids.push(envelope.id);
        types.push(envelope.event_type.clone());
        payloads.push(payload);
        sensitive.push(envelope.sensitive);
    }

    sqlx::query(
        "INSERT INTO outbox.events (id, event_type, payload, sensitive) \
         SELECT * FROM UNNEST($1::uuid[], $2::text[], $3::jsonb[], $4::boolean[])",
    )
    .bind(ids)
    .bind(types)
    .bind(payloads)
    .bind(sensitive)
    .execute(&mut *conn)
    .await
    .map_err(repository_error)?;
    Ok(())
}

async fn notify(conn: &mut PgConnection) -> Result<(), RepositoryError> {
    sqlx::query("SELECT pg_notify('outbox', '')")
        .execute(&mut *conn)
        .await
        .map_err(repository_error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use sqlx::postgres::PgListener;
    use sqlx::{PgPool, Row};
    use uuid::Uuid;

    use super::*;
    use crate::actor::Caller;
    use crate::events::{CompanyRemoved, LoginCodeRequested, PartnerPurged, UserPurged};
    use crate::value_objects::{Channel, LoginCodePurpose};

    async fn create_table(pool: &PgPool) {
        sqlx::raw_sql(
            "CREATE SCHEMA outbox; \
             CREATE TABLE outbox.events ( \
               id              UUID PRIMARY KEY, \
               event_type      TEXT NOT NULL, \
               payload         JSONB NOT NULL, \
               sensitive       BOOLEAN NOT NULL DEFAULT false, \
               created_at      TIMESTAMPTZ NOT NULL DEFAULT now(), \
               attempts        INT NOT NULL DEFAULT 0, \
               next_attempt_at TIMESTAMPTZ NOT NULL DEFAULT now(), \
               last_error      TEXT, \
               failed_at       TIMESTAMPTZ \
             ); \
             CREATE INDEX events_pending_idx ON outbox.events (created_at, id) WHERE failed_at IS NULL;",
        )
        .execute(pool)
        .await
        .unwrap();
    }

    fn caller() -> Caller {
        Caller::system(Some(Uuid::now_v7()))
    }

    fn user_purged() -> EventEnvelope {
        EventEnvelope::new(
            &caller(),
            &UserPurged {
                user_id: Uuid::now_v7(),
            },
        )
    }

    fn company_removed() -> EventEnvelope {
        EventEnvelope::new(
            &caller(),
            &CompanyRemoved {
                company_id: Uuid::now_v7(),
            },
        )
    }

    fn login_code() -> EventEnvelope {
        EventEnvelope::new(
            &caller(),
            &LoginCodeRequested {
                user_id: Uuid::now_v7(),
                purpose: LoginCodePurpose::Login,
                channel: Channel::Email,
                destination: "ana@example.com".into(),
                code: "123456".into(),
                expires_at: chrono::Utc::now(),
            },
        )
    }

    fn action() -> ActionPerformed {
        ActionPerformed::new(&caller(), "party.user.purge", "user", Uuid::now_v7())
    }

    fn types(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    async fn insert_events(pool: &PgPool, events: &[EventEnvelope]) {
        let mut conn = pool.acquire().await.unwrap();
        enqueue_events(&mut conn, events).await.unwrap();
    }

    async fn claim_all(pool: &PgPool, event_types: &[&str]) -> Vec<EventEnvelope> {
        let mut conn = pool.acquire().await.unwrap();
        claim(&mut conn, &types(event_types), 100).await.unwrap()
    }

    async fn retry_times(pool: &PgPool, id: Uuid, times: usize) {
        let mut conn = pool.acquire().await.unwrap();
        for _ in 0..times {
            retry(&mut conn, id, "subscriber failed").await.unwrap();
        }
    }

    async fn row(pool: &PgPool, id: Uuid) -> sqlx::postgres::PgRow {
        sqlx::query(
            "SELECT event_type, payload, sensitive, attempts, last_error, failed_at, \
                    next_attempt_at > now() AS delayed \
             FROM outbox.events WHERE id = $1",
        )
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn count(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM outbox.events")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn enqueue_writes_the_action_and_the_events(pool: PgPool) {
        create_table(&pool).await;
        let action = action();
        let event = user_purged();
        let mut conn = pool.acquire().await.unwrap();

        enqueue(&mut conn, &action, std::slice::from_ref(&event))
            .await
            .unwrap();

        let claimed = claim_all(&pool, &["ActionPerformed", "UserPurged"]).await;
        assert_eq!(claimed.len(), 2);
        let audit = claimed
            .iter()
            .find(|envelope| envelope.event_type == "ActionPerformed")
            .unwrap();
        assert_eq!(audit.decode::<ActionPerformed>().ok(), Some(action));
        assert!(claimed.contains(&event));
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn enqueue_stores_the_whole_envelope_type_and_sensitive_flag(pool: PgPool) {
        create_table(&pool).await;
        let event = login_code();

        insert_events(&pool, std::slice::from_ref(&event)).await;

        let stored = row(&pool, event.id).await;
        assert_eq!(stored.get::<String, _>("event_type"), "LoginCodeRequested");
        assert!(stored.get::<bool, _>("sensitive"));
        assert_eq!(
            stored.get::<serde_json::Value, _>("payload"),
            serde_json::to_value(&event).unwrap()
        );
        assert_eq!(stored.get::<i32, _>("attempts"), 0);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn enqueue_is_rolled_back_with_the_transaction(pool: PgPool) {
        create_table(&pool).await;
        let mut tx = pool.begin().await.unwrap();

        enqueue(&mut tx, &action(), &[user_purged()]).await.unwrap();
        tx.rollback().await.unwrap();

        assert_eq!(count(&pool).await, 0);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn enqueue_notifies_the_dispatcher_on_commit(pool: PgPool) {
        create_table(&pool).await;
        let mut listener = PgListener::connect_with(&pool).await.unwrap();
        listener.listen("outbox").await.unwrap();
        let mut tx = pool.begin().await.unwrap();

        enqueue(&mut tx, &action(), &[]).await.unwrap();
        tx.commit().await.unwrap();

        let notification = tokio::time::timeout(std::time::Duration::from_secs(5), listener.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(notification.channel(), "outbox");
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn enqueue_events_with_no_events_writes_nothing(pool: PgPool) {
        create_table(&pool).await;

        insert_events(&pool, &[]).await;

        assert_eq!(count(&pool).await, 0);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn enqueue_of_an_existing_id_is_a_conflict(pool: PgPool) {
        create_table(&pool).await;
        let event = user_purged();
        insert_events(&pool, std::slice::from_ref(&event)).await;
        let mut conn = pool.acquire().await.unwrap();

        let result = enqueue_events(&mut conn, &[event]).await;

        assert!(matches!(result, Err(RepositoryError::Conflict(_))));
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn claim_takes_only_the_requested_types(pool: PgPool) {
        create_table(&pool).await;
        let wanted = user_purged();
        insert_events(&pool, &[wanted.clone(), company_removed()]).await;

        let claimed = claim_all(&pool, &["UserPurged"]).await;

        assert_eq!(claimed, vec![wanted]);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn claim_orders_by_creation_and_respects_the_limit(pool: PgPool) {
        create_table(&pool).await;
        let first = user_purged();
        let second = user_purged();
        let third = user_purged();
        insert_events(&pool, std::slice::from_ref(&first)).await;
        insert_events(&pool, std::slice::from_ref(&second)).await;
        insert_events(&pool, std::slice::from_ref(&third)).await;
        let mut conn = pool.acquire().await.unwrap();

        let claimed = claim(&mut conn, &types(&["UserPurged"]), 2).await.unwrap();

        assert_eq!(claimed, vec![first, second]);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn claim_skips_events_waiting_for_a_retry(pool: PgPool) {
        create_table(&pool).await;
        let event = user_purged();
        insert_events(&pool, std::slice::from_ref(&event)).await;
        retry_times(&pool, event.id, 1).await;

        assert!(claim_all(&pool, &["UserPurged"]).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn claim_skips_failed_events(pool: PgPool) {
        create_table(&pool).await;
        let event = user_purged();
        insert_events(&pool, std::slice::from_ref(&event)).await;
        sqlx::query(
            "UPDATE outbox.events SET failed_at = now(), next_attempt_at = now() - interval '1 hour'",
        )
        .execute(&pool)
        .await
        .unwrap();

        assert!(claim_all(&pool, &["UserPurged"]).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn claim_skips_events_locked_by_another_transaction(pool: PgPool) {
        create_table(&pool).await;
        let first = user_purged();
        let second = user_purged();
        insert_events(&pool, &[first.clone(), second.clone()]).await;
        let mut holder = pool.begin().await.unwrap();
        let held = claim(&mut holder, &types(&["UserPurged"]), 1)
            .await
            .unwrap();
        let mut other = pool.begin().await.unwrap();

        let claimed = claim(&mut other, &types(&["UserPurged"]), 10)
            .await
            .unwrap();

        assert_eq!(held.len(), 1);
        assert_eq!(claimed.len(), 1);
        assert_ne!(held[0].id, claimed[0].id);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn delete_removes_the_event(pool: PgPool) {
        create_table(&pool).await;
        let kept = user_purged();
        let removed = user_purged();
        insert_events(&pool, &[kept.clone(), removed.clone()]).await;
        let mut conn = pool.acquire().await.unwrap();

        delete(&mut conn, removed.id).await.unwrap();

        assert_eq!(claim_all(&pool, &["UserPurged"]).await, vec![kept]);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn retry_records_the_error_and_delays_the_next_attempt(pool: PgPool) {
        create_table(&pool).await;
        let event = user_purged();
        insert_events(&pool, std::slice::from_ref(&event)).await;

        retry_times(&pool, event.id, 1).await;

        let stored = row(&pool, event.id).await;
        assert_eq!(stored.get::<i32, _>("attempts"), 1);
        assert_eq!(
            stored.get::<Option<String>, _>("last_error").as_deref(),
            Some("subscriber failed")
        );
        assert!(stored.get::<bool, _>("delayed"));
        assert!(
            stored
                .get::<Option<chrono::DateTime<chrono::Utc>>, _>("failed_at")
                .is_none()
        );
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn retry_backs_off_exponentially_up_to_one_hour(pool: PgPool) {
        create_table(&pool).await;
        let event = user_purged();
        insert_events(&pool, std::slice::from_ref(&event)).await;

        let mut delays = Vec::new();
        for _ in 0..9 {
            retry_times(&pool, event.id, 1).await;
            let seconds: f64 = sqlx::query_scalar(
                "SELECT EXTRACT(EPOCH FROM next_attempt_at - now())::float8 FROM outbox.events WHERE id = $1",
            )
            .bind(event.id)
            .fetch_one(&pool)
            .await
            .unwrap();
            delays.push(seconds.round() as i64);
        }

        assert_eq!(delays, vec![5, 10, 20, 40, 80, 160, 320, 640, 1280]);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn retry_caps_the_delay_at_one_hour(pool: PgPool) {
        create_table(&pool).await;
        let event = user_purged();
        insert_events(&pool, std::slice::from_ref(&event)).await;
        sqlx::query("UPDATE outbox.events SET attempts = 11 WHERE id = $1")
            .bind(event.id)
            .execute(&pool)
            .await
            .unwrap();

        retry_times(&pool, event.id, 1).await;

        let seconds: f64 = sqlx::query_scalar(
            "SELECT EXTRACT(EPOCH FROM next_attempt_at - now())::float8 FROM outbox.events WHERE id = $1",
        )
        .bind(event.id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(seconds.round() as i64, 3600);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn retry_fails_the_event_on_the_tenth_attempt(pool: PgPool) {
        create_table(&pool).await;
        let event = user_purged();
        insert_events(&pool, std::slice::from_ref(&event)).await;

        retry_times(&pool, event.id, 9).await;
        let ninth = row(&pool, event.id).await;
        retry_times(&pool, event.id, 1).await;
        let tenth = row(&pool, event.id).await;

        assert!(
            ninth
                .get::<Option<chrono::DateTime<chrono::Utc>>, _>("failed_at")
                .is_none()
        );
        assert_eq!(tenth.get::<i32, _>("attempts"), 10);
        assert!(
            tenth
                .get::<Option<chrono::DateTime<chrono::Utc>>, _>("failed_at")
                .is_some()
        );
        assert_eq!(
            tenth.get::<serde_json::Value, _>("payload"),
            serde_json::to_value(&event).unwrap()
        );
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn retry_clears_a_sensitive_payload_when_it_fails(pool: PgPool) {
        create_table(&pool).await;
        let event = login_code();
        insert_events(&pool, std::slice::from_ref(&event)).await;

        retry_times(&pool, event.id, 9).await;
        let ninth = row(&pool, event.id).await;
        retry_times(&pool, event.id, 1).await;
        let tenth = row(&pool, event.id).await;

        assert_eq!(
            ninth.get::<serde_json::Value, _>("payload"),
            serde_json::to_value(&event).unwrap()
        );
        assert_eq!(
            tenth.get::<serde_json::Value, _>("payload"),
            serde_json::json!({})
        );
    }

    async fn fail(pool: &PgPool, id: Uuid) {
        retry_times(pool, id, 10).await;
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn requeue_by_id_puts_only_that_failed_event_back(pool: PgPool) {
        create_table(&pool).await;
        let target = user_purged();
        let other = user_purged();
        insert_events(&pool, &[target.clone(), other.clone()]).await;
        fail(&pool, target.id).await;
        fail(&pool, other.id).await;
        let mut conn = pool.acquire().await.unwrap();

        let requeued = requeue(&mut conn, Some(target.id), None).await.unwrap();

        assert_eq!(requeued, 1);
        let stored = row(&pool, target.id).await;
        assert_eq!(stored.get::<i32, _>("attempts"), 0);
        assert!(stored.get::<Option<String>, _>("last_error").is_none());
        assert!(!stored.get::<bool, _>("delayed"));
        assert_eq!(claim_all(&pool, &["UserPurged"]).await, vec![target]);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn requeue_by_type_puts_back_every_failed_event_of_that_type(pool: PgPool) {
        create_table(&pool).await;
        let first = user_purged();
        let second = user_purged();
        let other = company_removed();
        insert_events(&pool, &[first.clone(), second.clone(), other.clone()]).await;
        for id in [first.id, second.id, other.id] {
            fail(&pool, id).await;
        }
        let mut conn = pool.acquire().await.unwrap();

        let requeued = requeue(&mut conn, None, Some("UserPurged")).await.unwrap();

        assert_eq!(requeued, 2);
        assert!(claim_all(&pool, &["CompanyRemoved"]).await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn requeue_with_id_and_type_needs_both_to_match(pool: PgPool) {
        create_table(&pool).await;
        let event = user_purged();
        insert_events(&pool, std::slice::from_ref(&event)).await;
        fail(&pool, event.id).await;
        let mut conn = pool.acquire().await.unwrap();

        let requeued = requeue(&mut conn, Some(event.id), Some("CompanyRemoved"))
            .await
            .unwrap();

        assert_eq!(requeued, 0);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn requeue_never_puts_back_a_sensitive_event(pool: PgPool) {
        create_table(&pool).await;
        let event = login_code();
        insert_events(&pool, std::slice::from_ref(&event)).await;
        fail(&pool, event.id).await;
        let mut conn = pool.acquire().await.unwrap();

        let requeued = requeue(&mut conn, Some(event.id), None).await.unwrap();

        assert_eq!(requeued, 0);
        assert!(
            row(&pool, event.id)
                .await
                .get::<Option<chrono::DateTime<chrono::Utc>>, _>("failed_at")
                .is_some()
        );
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn requeue_ignores_events_that_did_not_fail(pool: PgPool) {
        create_table(&pool).await;
        let event = user_purged();
        insert_events(&pool, std::slice::from_ref(&event)).await;
        retry_times(&pool, event.id, 3).await;
        let mut conn = pool.acquire().await.unwrap();

        let requeued = requeue(&mut conn, Some(event.id), None).await.unwrap();

        assert_eq!(requeued, 0);
        assert_eq!(row(&pool, event.id).await.get::<i32, _>("attempts"), 3);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn requeue_notifies_the_dispatcher(pool: PgPool) {
        create_table(&pool).await;
        let event = EventEnvelope::new(
            &caller(),
            &PartnerPurged {
                partner_id: Uuid::now_v7(),
                company_id: Uuid::now_v7(),
            },
        );
        insert_events(&pool, std::slice::from_ref(&event)).await;
        fail(&pool, event.id).await;
        let mut listener = PgListener::connect_with(&pool).await.unwrap();
        listener.listen("outbox").await.unwrap();
        let mut conn = pool.acquire().await.unwrap();

        requeue(&mut conn, Some(event.id), None).await.unwrap();

        let notification = tokio::time::timeout(std::time::Duration::from_secs(5), listener.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(notification.channel(), "outbox");
    }
}
