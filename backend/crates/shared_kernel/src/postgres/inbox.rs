use sqlx::{AssertSqlSafe, PgConnection};

use crate::error::RepositoryError;
use crate::events::InboxEntry;

pub async fn record(
    conn: &mut PgConnection,
    table: &'static str,
    entry: &InboxEntry,
) -> Result<bool, RepositoryError> {
    check_table(table)?;

    let result = sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO {table} (event_id, subscriber) VALUES ($1, $2) ON CONFLICT DO NOTHING"
    )))
    .bind(entry.event_id)
    .bind(entry.subscriber)
    .execute(&mut *conn)
    .await?;

    Ok(result.rows_affected() == 1)
}

pub async fn contains(
    conn: &mut PgConnection,
    table: &'static str,
    entry: &InboxEntry,
) -> Result<bool, RepositoryError> {
    check_table(table)?;

    let exists = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT EXISTS (SELECT 1 FROM {table} WHERE event_id = $1 AND subscriber = $2)"
    )))
    .bind(entry.event_id)
    .bind(entry.subscriber)
    .fetch_one(&mut *conn)
    .await?;

    Ok(exists)
}

pub(super) fn check_table(table: &str) -> Result<(), RepositoryError> {
    let is_identifier = |part: &str| {
        let mut characters = part.chars();
        characters
            .next()
            .is_some_and(|character| character.is_ascii_lowercase() || character == '_')
            && characters.all(|character| {
                character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
            })
    };

    match table.split_once('.') {
        Some((schema, name)) if is_identifier(schema) && is_identifier(name) => Ok(()),
        _ => Err(RepositoryError::Unexpected(
            format!("invalid table name: {table}").into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;

    const TABLE: &str = "testing.inbox";

    async fn create_inbox(pool: &PgPool) {
        sqlx::raw_sql(
            "CREATE SCHEMA testing;
             CREATE TABLE testing.inbox (
               event_id     UUID NOT NULL,
               subscriber   TEXT NOT NULL,
               processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
               PRIMARY KEY (event_id, subscriber)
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
    async fn record_returns_true_the_first_time(pool: PgPool) {
        create_inbox(&pool).await;
        let mut conn = pool.acquire().await.unwrap();

        assert!(
            record(&mut conn, TABLE, &entry("testing.UserPurged"))
                .await
                .unwrap()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn record_returns_false_when_already_recorded(pool: PgPool) {
        create_inbox(&pool).await;
        let mut conn = pool.acquire().await.unwrap();
        let entry = entry("testing.UserPurged");
        record(&mut conn, TABLE, &entry).await.unwrap();

        assert!(!record(&mut conn, TABLE, &entry).await.unwrap());
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_event_is_recorded_once_per_subscriber(pool: PgPool) {
        create_inbox(&pool).await;
        let mut conn = pool.acquire().await.unwrap();
        let first = entry("testing.First");
        let second = InboxEntry {
            subscriber: "testing.Second",
            ..first
        };
        record(&mut conn, TABLE, &first).await.unwrap();

        assert!(record(&mut conn, TABLE, &second).await.unwrap());
    }

    #[sqlx::test(migrations = false)]
    async fn contains_is_true_only_after_record(pool: PgPool) {
        create_inbox(&pool).await;
        let mut conn = pool.acquire().await.unwrap();
        let entry = entry("testing.UserPurged");

        assert!(!contains(&mut conn, TABLE, &entry).await.unwrap());
        record(&mut conn, TABLE, &entry).await.unwrap();
        assert!(contains(&mut conn, TABLE, &entry).await.unwrap());
    }

    #[sqlx::test(migrations = false)]
    async fn record_rolls_back_with_its_transaction(pool: PgPool) {
        create_inbox(&pool).await;
        let entry = entry("testing.UserPurged");

        let mut tx = pool.begin().await.unwrap();
        record(&mut tx, TABLE, &entry).await.unwrap();
        tx.rollback().await.unwrap();

        let mut conn = pool.acquire().await.unwrap();
        assert!(!contains(&mut conn, TABLE, &entry).await.unwrap());
    }

    #[sqlx::test(migrations = false)]
    async fn a_repeated_entry_leaves_a_single_row_and_the_first_time_stays_recorded(pool: PgPool) {
        create_inbox(&pool).await;
        let entry = entry("testing.UserPurged");

        let mut tx = pool.begin().await.unwrap();
        let first = record(&mut tx, TABLE, &entry).await.unwrap();
        let second = record(&mut tx, TABLE, &entry).await.unwrap();
        tx.commit().await.unwrap();

        assert!(first);
        assert!(!second);
        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM testing.inbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(rows, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn each_module_inbox_keeps_its_own_entries(pool: PgPool) {
        create_inbox(&pool).await;
        sqlx::raw_sql(
            "CREATE SCHEMA other;
             CREATE TABLE other.inbox (
               event_id     UUID NOT NULL,
               subscriber   TEXT NOT NULL,
               processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
               PRIMARY KEY (event_id, subscriber)
             );",
        )
        .execute(&pool)
        .await
        .unwrap();
        let mut conn = pool.acquire().await.unwrap();
        let entry = entry("testing.UserPurged");

        assert!(record(&mut conn, TABLE, &entry).await.unwrap());
        assert!(!contains(&mut conn, "other.inbox", &entry).await.unwrap());
        assert!(record(&mut conn, "other.inbox", &entry).await.unwrap());
    }

    #[sqlx::test(migrations = false)]
    async fn record_in_a_table_that_does_not_exist_is_unexpected(pool: PgPool) {
        let mut conn = pool.acquire().await.unwrap();

        let result = record(&mut conn, TABLE, &entry("testing.UserPurged")).await;

        assert!(matches!(result, Err(RepositoryError::Unexpected(_))));
    }

    #[sqlx::test(migrations = false)]
    async fn contains_rejects_a_table_name_that_is_not_schema_qualified(pool: PgPool) {
        let mut conn = pool.acquire().await.unwrap();

        let result = contains(&mut conn, "inbox", &entry("testing.UserPurged")).await;

        assert!(matches!(result, Err(RepositoryError::Unexpected(_))));
    }

    #[sqlx::test(migrations = false)]
    async fn rejects_a_table_name_that_is_not_schema_qualified(pool: PgPool) {
        let mut conn = pool.acquire().await.unwrap();

        let result = record(&mut conn, "inbox", &entry("testing.UserPurged")).await;

        assert!(matches!(result, Err(RepositoryError::Unexpected(_))));
    }

    #[test]
    fn accepts_only_plain_schema_qualified_identifiers() {
        assert!(check_table("weighing.inbox").is_ok());
        assert!(check_table("data_export.inbox").is_ok());
        assert!(check_table("weighing.inbox; DROP TABLE x").is_err());
        assert!(check_table("Weighing.inbox").is_err());
        assert!(check_table("a.b.c").is_err());
        assert!(check_table(".inbox").is_err());
    }
}
