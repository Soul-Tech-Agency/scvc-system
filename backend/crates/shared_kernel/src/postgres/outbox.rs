use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use uuid::Uuid;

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

#[derive(Debug)]
pub struct Claimed {
    pub events: Vec<EventEnvelope>,
    pub rows: usize,
}

pub async fn claim(
    conn: &mut PgConnection,
    event_types: &[String],
    limit: i64,
) -> Result<Claimed, RepositoryError> {
    let rows: Vec<(Uuid, String, serde_json::Value)> = sqlx::query_as(
        "SELECT id, event_type, payload FROM outbox.events \
         WHERE failed_at IS NULL AND next_attempt_at <= now() AND event_type = ANY($1) \
         ORDER BY created_at, id \
         LIMIT $2 \
         FOR UPDATE SKIP LOCKED",
    )
    .bind(event_types)
    .bind(limit)
    .fetch_all(&mut *conn)
    .await?;

    let claimed = rows.len();
    let mut envelopes = Vec::with_capacity(claimed);
    let mut undecodable = Vec::new();
    for (id, event_type, payload) in rows {
        match serde_json::from_value::<EventEnvelope>(payload) {
            Ok(envelope) => envelopes.push(envelope),
            Err(_) => {
                tracing::error!(event_id = %id, event_type = %event_type, "undecodable outbox envelope");
                undecodable.push(id);
            }
        }
    }

    if !undecodable.is_empty() {
        sqlx::query(
            "UPDATE outbox.events SET \
               attempts   = attempts + 1, \
               failed_at  = now(), \
               last_error = 'undecodable envelope', \
               payload    = CASE WHEN sensitive THEN '{}'::jsonb ELSE payload END \
             WHERE id = ANY($1)",
        )
        .bind(&undecodable)
        .execute(&mut *conn)
        .await?;
    }

    Ok(Claimed {
        events: envelopes,
        rows: claimed,
    })
}

pub async fn delete(conn: &mut PgConnection, id: Uuid) -> Result<(), RepositoryError> {
    sqlx::query("DELETE FROM outbox.events WHERE id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub async fn retry(conn: &mut PgConnection, id: Uuid, error: &str) -> Result<(), RepositoryError> {
    let row: Option<(bool, Option<String>)> = sqlx::query_as(
        "SELECT sensitive, payload->'payload'->>'expires_at' FROM outbox.events WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let expired =
        matches!(row, Some((true, Some(expires_at))) if has_expired(&expires_at, Utc::now()));

    sqlx::query(
        "UPDATE outbox.events SET \
           attempts        = attempts + 1, \
           last_error      = CASE WHEN sensitive THEN 'sensitive event failed' ELSE $2 END, \
           next_attempt_at = now() + LEAST(power(2, attempts) * interval '5 seconds', interval '1 hour'), \
           failed_at       = CASE WHEN attempts + 1 >= 10 OR $3 THEN now() END, \
           payload         = CASE WHEN sensitive AND (attempts + 1 >= 10 OR $3) THEN '{}'::jsonb ELSE payload END \
         WHERE id = $1",
    )
    .bind(id)
    .bind(error)
    .bind(expired)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub async fn expire_sensitive(conn: &mut PgConnection) -> Result<u64, RepositoryError> {
    let rows: Vec<(Uuid, Option<String>)> = sqlx::query_as(
        "SELECT id, payload->'payload'->>'expires_at' FROM outbox.events \
         WHERE sensitive AND failed_at IS NULL \
         FOR UPDATE SKIP LOCKED",
    )
    .fetch_all(&mut *conn)
    .await?;
    let now = Utc::now();
    let expired: Vec<Uuid> = rows
        .into_iter()
        .filter(|(_, expires_at)| {
            expires_at
                .as_deref()
                .is_some_and(|value| has_expired(value, now))
        })
        .map(|(id, _)| id)
        .collect();
    if expired.is_empty() {
        return Ok(0);
    }

    let result = sqlx::query(
        "UPDATE outbox.events SET \
           failed_at  = now(), \
           last_error = 'sensitive event expired', \
           payload    = '{}'::jsonb \
         WHERE id = ANY($1)",
    )
    .bind(&expired)
    .execute(&mut *conn)
    .await?;
    Ok(result.rows_affected())
}

fn has_expired(expires_at: &str, now: DateTime<Utc>) -> bool {
    DateTime::parse_from_rfc3339(expires_at).is_ok_and(|expires_at| expires_at <= now)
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
    .await?;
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
        let payload = stored_payload(envelope)?;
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
    .await?;
    Ok(())
}

fn stored_payload(envelope: &EventEnvelope) -> Result<serde_json::Value, RepositoryError> {
    if envelope.payload.is_null() {
        return Err(RepositoryError::Unexpected(
            format!(
                "the payload of {} could not be serialized",
                envelope.event_type
            )
            .into(),
        ));
    }
    serde_json::to_value(envelope).map_err(|error| RepositoryError::Unexpected(Box::new(error)))
}

async fn notify(conn: &mut PgConnection) -> Result<(), RepositoryError> {
    sqlx::query("SELECT pg_notify('outbox', '')")
        .execute(&mut *conn)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, Utc};
    use sqlx::PgPool;

    use super::*;
    use crate::actor::Caller;
    use crate::events::{LoginCodeRequested, UserConfirmed, UserPurged};
    use crate::value_objects::{Channel, LoginCodePurpose};

    const MIGRATION: &str =
        include_str!("../../../../app/migrations/20261120000000_create_outbox_events.up.sql");

    #[derive(serde::Serialize, serde::Deserialize)]
    struct Unserializable {
        by_pair: std::collections::HashMap<(u8, u8), u8>,
    }

    impl crate::events::Event for Unserializable {
        const TYPE: &'static str = "Unserializable";
    }

    #[test]
    fn an_envelope_whose_payload_failed_to_serialize_is_never_stored() {
        let envelope = EventEnvelope::new(
            &Caller::system(None),
            &Unserializable {
                by_pair: [((1, 2), 3)].into(),
            },
        );

        assert!(matches!(
            stored_payload(&envelope),
            Err(RepositoryError::Unexpected(_))
        ));
        assert!(stored_payload(&confirmed()).is_ok());
    }

    async fn setup(pool: &PgPool) {
        sqlx::raw_sql("CREATE SCHEMA outbox")
            .execute(pool)
            .await
            .unwrap();
        sqlx::raw_sql(MIGRATION).execute(pool).await.unwrap();
    }

    fn confirmed() -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(None),
            &UserConfirmed {
                user_id: Uuid::now_v7(),
            },
        )
    }

    fn login_code(expires_in: Duration) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(None),
            &LoginCodeRequested {
                user_id: Uuid::now_v7(),
                purpose: LoginCodePurpose::Login,
                channel: Channel::Email,
                destination: "ana@example.com".into(),
                code: "123456".into(),
                expires_at: Utc::now() + expires_in,
            },
        )
    }

    fn types(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[derive(Debug, PartialEq, sqlx::FromRow)]
    struct Row {
        attempts: i32,
        last_error: Option<String>,
        failed: bool,
        payload: serde_json::Value,
        sensitive: bool,
    }

    async fn row(pool: &PgPool, id: Uuid) -> Option<Row> {
        sqlx::query_as(
            "SELECT attempts, last_error, failed_at IS NOT NULL AS failed, payload, sensitive \
             FROM outbox.events WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(pool)
        .await
        .unwrap()
    }

    async fn make_due(pool: &PgPool, id: Uuid) {
        sqlx::query("UPDATE outbox.events SET next_attempt_at = now() WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn enqueue_writes_the_action_and_the_events_whole(pool: PgPool) {
        setup(&pool).await;
        let actor = Caller::system(None);
        let action = ActionPerformed::new(&actor, "party.user.confirm", "user", Uuid::now_v7());
        let event = confirmed();
        let sensitive = login_code(Duration::minutes(10));
        let mut conn = pool.acquire().await.unwrap();

        enqueue(&mut conn, &action, &[event.clone(), sensitive.clone()])
            .await
            .unwrap();

        let stored = row(&pool, event.id).await.unwrap();
        assert_eq!(stored.payload, serde_json::to_value(&event).unwrap());
        assert!(!stored.sensitive);
        assert!(row(&pool, sensitive.id).await.unwrap().sensitive);
        let audits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(audits, 1);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn enqueue_events_with_nothing_writes_nothing(pool: PgPool) {
        setup(&pool).await;
        let mut conn = pool.acquire().await.unwrap();

        enqueue_events(&mut conn, &[]).await.unwrap();

        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox.events")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 0);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn claim_returns_due_events_of_the_given_types_in_order(pool: PgPool) {
        setup(&pool).await;
        let first = confirmed();
        let second = confirmed();
        let other = EventEnvelope::new(
            &Caller::system(None),
            &UserPurged {
                user_id: Uuid::now_v7(),
            },
        );
        let mut conn = pool.acquire().await.unwrap();
        enqueue_events(&mut conn, &[first.clone(), second.clone(), other])
            .await
            .unwrap();

        let claimed = claim(&mut conn, &types(&["UserConfirmed"]), 20)
            .await
            .unwrap()
            .events;

        assert_eq!(claimed, vec![first, second]);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn claim_respects_the_limit(pool: PgPool) {
        setup(&pool).await;
        let mut conn = pool.acquire().await.unwrap();
        enqueue_events(&mut conn, &[confirmed(), confirmed(), confirmed()])
            .await
            .unwrap();

        let claimed = claim(&mut conn, &types(&["UserConfirmed"]), 2)
            .await
            .unwrap()
            .events;

        assert_eq!(claimed.len(), 2);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn claim_skips_rows_locked_by_another_transaction(pool: PgPool) {
        setup(&pool).await;
        let event = confirmed();
        let mut conn = pool.acquire().await.unwrap();
        enqueue_events(&mut conn, std::slice::from_ref(&event))
            .await
            .unwrap();
        let mut holder = pool.begin().await.unwrap();
        assert_eq!(
            claim(&mut holder, &types(&["UserConfirmed"]), 20)
                .await
                .unwrap()
                .events
                .len(),
            1
        );

        let claimed = claim(&mut conn, &types(&["UserConfirmed"]), 20)
            .await
            .unwrap()
            .events;

        assert!(claimed.is_empty());
    }

    async fn insert_raw(pool: &PgPool, id: Uuid, payload: serde_json::Value, sensitive: bool) {
        sqlx::query(
            "INSERT INTO outbox.events (id, event_type, payload, sensitive) VALUES ($1, 'UserConfirmed', $2, $3)",
        )
        .bind(id)
        .bind(payload)
        .bind(sensitive)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn claim_marks_an_undecodable_row_failed_and_returns_the_others(pool: PgPool) {
        setup(&pool).await;
        let good = confirmed();
        let bad = Uuid::now_v7();
        let mut conn = pool.acquire().await.unwrap();
        insert_raw(&pool, bad, serde_json::json!({ "broken": true }), false).await;
        enqueue_events(&mut conn, std::slice::from_ref(&good))
            .await
            .unwrap();

        let mut tx = pool.begin().await.unwrap();
        let claimed = claim(&mut tx, &types(&["UserConfirmed"]), 20)
            .await
            .unwrap()
            .events;
        tx.commit().await.unwrap();

        assert_eq!(claimed, vec![good]);
        let stored = row(&pool, bad).await.unwrap();
        assert_eq!(stored.attempts, 1);
        assert!(stored.failed);
        assert_eq!(stored.last_error.as_deref(), Some("undecodable envelope"));
        assert_eq!(stored.payload, serde_json::json!({ "broken": true }));
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn claim_clears_an_undecodable_sensitive_row(pool: PgPool) {
        setup(&pool).await;
        let bad = Uuid::now_v7();
        insert_raw(&pool, bad, serde_json::json!({ "code": "123456" }), true).await;
        let mut conn = pool.acquire().await.unwrap();

        let claimed = claim(&mut conn, &types(&["UserConfirmed"]), 20)
            .await
            .unwrap()
            .events;

        assert!(claimed.is_empty());
        let stored = row(&pool, bad).await.unwrap();
        assert!(stored.failed);
        assert_eq!(stored.payload, serde_json::json!({}));
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn delete_removes_the_event(pool: PgPool) {
        setup(&pool).await;
        let event = confirmed();
        let mut conn = pool.acquire().await.unwrap();
        enqueue_events(&mut conn, std::slice::from_ref(&event))
            .await
            .unwrap();

        delete(&mut conn, event.id).await.unwrap();

        assert_eq!(row(&pool, event.id).await, None);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn retry_records_the_error_and_postpones_the_event(pool: PgPool) {
        setup(&pool).await;
        let event = confirmed();
        let mut conn = pool.acquire().await.unwrap();
        enqueue_events(&mut conn, std::slice::from_ref(&event))
            .await
            .unwrap();

        retry(&mut conn, event.id, "party.UserConfirmed: timeout")
            .await
            .unwrap();

        let stored = row(&pool, event.id).await.unwrap();
        assert_eq!(stored.attempts, 1);
        assert_eq!(
            stored.last_error.as_deref(),
            Some("party.UserConfirmed: timeout")
        );
        assert!(!stored.failed);
        assert!(
            claim(&mut conn, &types(&["UserConfirmed"]), 20)
                .await
                .unwrap()
                .events
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn retry_marks_failed_at_the_tenth_attempt(pool: PgPool) {
        setup(&pool).await;
        let event = confirmed();
        let mut conn = pool.acquire().await.unwrap();
        enqueue_events(&mut conn, std::slice::from_ref(&event))
            .await
            .unwrap();

        for attempt in 1..=10 {
            retry(&mut conn, event.id, "boom").await.unwrap();
            assert_eq!(row(&pool, event.id).await.unwrap().failed, attempt == 10);
        }

        let stored = row(&pool, event.id).await.unwrap();
        assert_eq!(stored.payload, serde_json::to_value(&event).unwrap());
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn retry_never_stores_the_message_of_a_sensitive_event(pool: PgPool) {
        setup(&pool).await;
        let event = login_code(Duration::minutes(10));
        let mut conn = pool.acquire().await.unwrap();
        enqueue_events(&mut conn, std::slice::from_ref(&event))
            .await
            .unwrap();

        retry(
            &mut conn,
            event.id,
            "could not send 123456 to ana@example.com",
        )
        .await
        .unwrap();

        let stored = row(&pool, event.id).await.unwrap();
        assert_eq!(stored.last_error.as_deref(), Some("sensitive event failed"));
        assert!(!stored.failed);
        assert_eq!(stored.payload, serde_json::to_value(&event).unwrap());
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn retry_clears_an_expired_sensitive_event_at_once(pool: PgPool) {
        setup(&pool).await;
        let event = login_code(-Duration::seconds(1));
        let mut conn = pool.acquire().await.unwrap();
        enqueue_events(&mut conn, std::slice::from_ref(&event))
            .await
            .unwrap();

        retry(&mut conn, event.id, "boom").await.unwrap();

        let stored = row(&pool, event.id).await.unwrap();
        assert_eq!(stored.attempts, 1);
        assert!(stored.failed);
        assert_eq!(stored.payload, serde_json::json!({}));
    }

    #[test]
    fn has_expired_compares_a_valid_time_and_rejects_anything_else() {
        let now = Utc::now();

        assert!(has_expired(&(now - Duration::seconds(1)).to_rfc3339(), now));
        assert!(!has_expired(
            &(now + Duration::seconds(1)).to_rfc3339(),
            now
        ));
        assert!(!has_expired("2026-13-45T99:00:00Z", now));
        assert!(!has_expired("not a time", now));
    }

    async fn set_expires_at(pool: &PgPool, id: Uuid, value: serde_json::Value) {
        sqlx::query(
            "UPDATE outbox.events SET payload = jsonb_set(payload, '{payload,expires_at}', $2) WHERE id = $1",
        )
        .bind(id)
        .bind(value)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn retry_survives_an_invalid_expires_at(pool: PgPool) {
        setup(&pool).await;
        let event = login_code(Duration::hours(1));
        let mut conn = pool.acquire().await.unwrap();
        enqueue_events(&mut conn, std::slice::from_ref(&event))
            .await
            .unwrap();
        set_expires_at(&pool, event.id, serde_json::json!("2026-13-45T99:00:00Z")).await;

        retry(&mut conn, event.id, "boom").await.unwrap();

        let stored = row(&pool, event.id).await.unwrap();
        assert_eq!(stored.attempts, 1);
        assert!(!stored.failed);
        assert_eq!(stored.last_error.as_deref(), Some("sensitive event failed"));
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn expire_sensitive_clears_only_expired_sensitive_events(pool: PgPool) {
        setup(&pool).await;
        let expired = login_code(-Duration::seconds(1));
        let valid = login_code(Duration::hours(1));
        let invalid = login_code(Duration::hours(1));
        let plain = confirmed();
        let mut conn = pool.acquire().await.unwrap();
        enqueue_events(
            &mut conn,
            &[
                expired.clone(),
                valid.clone(),
                invalid.clone(),
                plain.clone(),
            ],
        )
        .await
        .unwrap();
        set_expires_at(&pool, invalid.id, serde_json::json!("not a time")).await;

        let cleared = expire_sensitive(&mut conn).await.unwrap();

        assert_eq!(cleared, 1);
        let stored = row(&pool, expired.id).await.unwrap();
        assert!(stored.failed);
        assert_eq!(stored.payload, serde_json::json!({}));
        assert_eq!(
            stored.last_error.as_deref(),
            Some("sensitive event expired")
        );
        for id in [valid.id, invalid.id, plain.id] {
            assert!(!row(&pool, id).await.unwrap().failed);
        }
        assert_eq!(expire_sensitive(&mut conn).await.unwrap(), 0);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn retry_clears_a_sensitive_event_at_the_tenth_attempt(pool: PgPool) {
        setup(&pool).await;
        let event = login_code(Duration::hours(1));
        let mut conn = pool.acquire().await.unwrap();
        enqueue_events(&mut conn, std::slice::from_ref(&event))
            .await
            .unwrap();

        for _ in 0..9 {
            retry(&mut conn, event.id, "boom").await.unwrap();
        }
        assert!(!row(&pool, event.id).await.unwrap().failed);
        retry(&mut conn, event.id, "boom").await.unwrap();

        let stored = row(&pool, event.id).await.unwrap();
        assert!(stored.failed);
        assert_eq!(stored.payload, serde_json::json!({}));
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn requeue_puts_failed_events_back_by_id_or_type(pool: PgPool) {
        setup(&pool).await;
        let by_id = confirmed();
        let by_type = EventEnvelope::new(
            &Caller::system(None),
            &UserPurged {
                user_id: Uuid::now_v7(),
            },
        );
        let untouched = confirmed();
        let mut conn = pool.acquire().await.unwrap();
        enqueue_events(
            &mut conn,
            &[by_id.clone(), by_type.clone(), untouched.clone()],
        )
        .await
        .unwrap();
        sqlx::query("UPDATE outbox.events SET failed_at = now(), attempts = 10, last_error = 'x'")
            .execute(&pool)
            .await
            .unwrap();

        assert_eq!(requeue(&mut conn, Some(by_id.id), None).await.unwrap(), 1);
        assert_eq!(
            requeue(&mut conn, None, Some("UserPurged")).await.unwrap(),
            1
        );

        for id in [by_id.id, by_type.id] {
            let stored = row(&pool, id).await.unwrap();
            assert_eq!(
                (stored.attempts, stored.last_error, stored.failed),
                (0, None, false)
            );
        }
        assert!(row(&pool, untouched.id).await.unwrap().failed);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn requeue_never_takes_back_sensitive_events(pool: PgPool) {
        setup(&pool).await;
        let event = login_code(-Duration::seconds(1));
        let mut conn = pool.acquire().await.unwrap();
        enqueue_events(&mut conn, std::slice::from_ref(&event))
            .await
            .unwrap();
        retry(&mut conn, event.id, "boom").await.unwrap();

        assert_eq!(requeue(&mut conn, Some(event.id), None).await.unwrap(), 0);
        assert!(row(&pool, event.id).await.unwrap().failed);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn requeued_event_is_claimed_again(pool: PgPool) {
        setup(&pool).await;
        let event = confirmed();
        let mut conn = pool.acquire().await.unwrap();
        enqueue_events(&mut conn, std::slice::from_ref(&event))
            .await
            .unwrap();
        for _ in 0..10 {
            retry(&mut conn, event.id, "boom").await.unwrap();
        }
        make_due(&pool, event.id).await;
        assert!(
            claim(&mut conn, &types(&["UserConfirmed"]), 20)
                .await
                .unwrap()
                .events
                .is_empty()
        );

        requeue(&mut conn, None, Some("UserConfirmed"))
            .await
            .unwrap();

        assert_eq!(
            claim(&mut conn, &types(&["UserConfirmed"]), 20)
                .await
                .unwrap()
                .events,
            vec![event]
        );
    }
}

#[cfg(test)]
mod qa_tests {
    use sqlx::postgres::PgListener;
    use sqlx::{PgPool, Row};
    use uuid::Uuid;

    use super::*;
    use crate::actor::Caller;
    use crate::events::{LoginCodeRequested, PartnerPurged, UserPurged};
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

    fn login_code() -> EventEnvelope {
        EventEnvelope::new(
            &caller(),
            &LoginCodeRequested {
                user_id: Uuid::now_v7(),
                purpose: LoginCodePurpose::Login,
                channel: Channel::Email,
                destination: "ana@example.com".into(),
                code: "123456".into(),
                expires_at: chrono::Utc::now() + chrono::Duration::minutes(10),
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
        claim(&mut conn, &types(event_types), 100)
            .await
            .unwrap()
            .events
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

    async fn fail(pool: &PgPool, id: Uuid) {
        retry_times(pool, id, 10).await;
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

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn retry_keeps_a_sensitive_event_that_has_not_expired(pool: PgPool) {
        create_table(&pool).await;
        let event = login_code();
        insert_events(&pool, std::slice::from_ref(&event)).await;

        retry_times(&pool, event.id, 1).await;

        let stored = row(&pool, event.id).await;
        assert!(
            stored
                .get::<Option<chrono::DateTime<chrono::Utc>>, _>("failed_at")
                .is_none()
        );
        assert_eq!(
            stored.get::<serde_json::Value, _>("payload"),
            serde_json::to_value(&event).unwrap()
        );
        assert_eq!(
            stored.get::<Option<String>, _>("last_error").as_deref(),
            Some("sensitive event failed")
        );
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn retry_clears_a_sensitive_event_without_expiry_only_at_the_tenth_attempt(pool: PgPool) {
        create_table(&pool).await;
        let id = Uuid::now_v7();
        let mut envelope = user_purged();
        envelope.id = id;
        envelope.sensitive = true;
        sqlx::query(
            "INSERT INTO outbox.events (id, event_type, payload, sensitive) VALUES ($1, 'Secret', $2, true)",
        )
        .bind(id)
        .bind(serde_json::to_value(&envelope).unwrap())
        .execute(&pool)
        .await
        .unwrap();

        retry_times(&pool, id, 9).await;
        let ninth = row(&pool, id).await;
        retry_times(&pool, id, 1).await;
        let tenth = row(&pool, id).await;

        assert!(
            ninth
                .get::<Option<chrono::DateTime<chrono::Utc>>, _>("failed_at")
                .is_none()
        );
        assert_ne!(
            ninth.get::<serde_json::Value, _>("payload"),
            serde_json::json!({})
        );
        assert!(
            tenth
                .get::<Option<chrono::DateTime<chrono::Utc>>, _>("failed_at")
                .is_some()
        );
        assert_eq!(
            tenth.get::<serde_json::Value, _>("payload"),
            serde_json::json!({})
        );
    }
}
