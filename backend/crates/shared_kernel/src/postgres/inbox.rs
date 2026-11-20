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

#[cfg(test)]
mod tests {
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;

    const TABLE: &str = "party.inbox";

    async fn create_table(pool: &PgPool) {
        sqlx::raw_sql(
            "CREATE SCHEMA party; \
             CREATE TABLE party.inbox ( \
               event_id     UUID NOT NULL, \
               subscriber   TEXT NOT NULL, \
               processed_at TIMESTAMPTZ NOT NULL DEFAULT now(), \
               PRIMARY KEY (event_id, subscriber) \
             );",
        )
        .execute(pool)
        .await
        .unwrap();
    }

    fn entry(subscriber: &'static str) -> InboxEntry {
        InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber,
        }
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn record_returns_true_the_first_time(pool: PgPool) {
        create_table(&pool).await;
        let mut conn = pool.acquire().await.unwrap();

        let recorded = record(&mut conn, TABLE, &entry("party.UserConfirmed"))
            .await
            .unwrap();

        assert!(recorded);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn record_returns_false_for_the_same_entry_again(pool: PgPool) {
        create_table(&pool).await;
        let entry = entry("party.UserConfirmed");
        let mut conn = pool.acquire().await.unwrap();
        record(&mut conn, TABLE, &entry).await.unwrap();

        let recorded = record(&mut conn, TABLE, &entry).await.unwrap();

        assert!(!recorded);
        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM party.inbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(rows, 1);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn record_keeps_each_subscriber_of_an_event_apart(pool: PgPool) {
        create_table(&pool).await;
        let first = entry("party.UserConfirmed");
        let second = InboxEntry {
            event_id: first.event_id,
            subscriber: "party.UserPurged",
        };
        let mut conn = pool.acquire().await.unwrap();
        record(&mut conn, TABLE, &first).await.unwrap();

        let recorded = record(&mut conn, TABLE, &second).await.unwrap();

        assert!(recorded);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn record_is_rolled_back_with_the_transaction(pool: PgPool) {
        create_table(&pool).await;
        let entry = entry("party.UserConfirmed");
        let mut tx = pool.begin().await.unwrap();
        record(&mut tx, TABLE, &entry).await.unwrap();
        tx.rollback().await.unwrap();
        let mut conn = pool.acquire().await.unwrap();

        assert!(!contains(&mut conn, TABLE, &entry).await.unwrap());
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn contains_is_false_before_and_true_after_record(pool: PgPool) {
        create_table(&pool).await;
        let entry = entry("notification.LoginCodeRequested");
        let mut conn = pool.acquire().await.unwrap();

        let before = contains(&mut conn, TABLE, &entry).await.unwrap();
        record(&mut conn, TABLE, &entry).await.unwrap();
        let after = contains(&mut conn, TABLE, &entry).await.unwrap();

        assert!(!before);
        assert!(after);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn contains_checks_the_subscriber_too(pool: PgPool) {
        create_table(&pool).await;
        let recorded = entry("party.UserConfirmed");
        let other = InboxEntry {
            event_id: recorded.event_id,
            subscriber: "party.UserPurged",
        };
        let mut conn = pool.acquire().await.unwrap();
        record(&mut conn, TABLE, &recorded).await.unwrap();

        assert!(!contains(&mut conn, TABLE, &other).await.unwrap());
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn record_on_a_missing_table_is_unexpected(pool: PgPool) {
        let mut conn = pool.acquire().await.unwrap();

        let result = record(&mut conn, TABLE, &entry("party.UserConfirmed")).await;

        assert!(matches!(result, Err(RepositoryError::Unexpected(_))));
    }
}
