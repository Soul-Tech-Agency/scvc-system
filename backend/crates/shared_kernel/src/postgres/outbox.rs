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
