use sqlx::{AssertSqlSafe, PgConnection};

use super::repository_error;
use crate::error::RepositoryError;
use crate::events::InboxEntry;

pub async fn record(
    conn: &mut PgConnection,
    table: &'static str,
    entry: &InboxEntry,
) -> Result<bool, RepositoryError> {
    let sql = format!(
        "INSERT INTO {table} (event_id, subscriber) VALUES ($1, $2) ON CONFLICT DO NOTHING"
    );
    let result = sqlx::query(AssertSqlSafe(sql))
        .bind(entry.event_id)
        .bind(entry.subscriber)
        .execute(&mut *conn)
        .await
        .map_err(repository_error)?;
    Ok(result.rows_affected() == 1)
}

pub async fn contains(
    conn: &mut PgConnection,
    table: &'static str,
    entry: &InboxEntry,
) -> Result<bool, RepositoryError> {
    let sql =
        format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE event_id = $1 AND subscriber = $2)");
    sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(entry.event_id)
        .bind(entry.subscriber)
        .fetch_one(&mut *conn)
        .await
        .map_err(repository_error)
}
