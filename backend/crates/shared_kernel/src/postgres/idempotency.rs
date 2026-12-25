use sqlx::{AssertSqlSafe, PgConnection};
use uuid::Uuid;

use super::inbox::check_table;
use crate::error::RepositoryError;
use crate::idempotency::{Attempt, CLAIMED, Stored};

pub async fn find(
    conn: &mut PgConnection,
    table: &'static str,
    attempt: &Attempt,
) -> Result<Option<Stored>, RepositoryError> {
    check_table(table)?;

    let stored: Option<(String, Uuid)> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT request_hash, record_id FROM {table}
         WHERE company_id = $1 AND caller_kind = $2 AND caller_id = $3 AND key = $4"
    )))
    .bind(attempt.company_id)
    .bind(attempt.caller_kind)
    .bind(attempt.caller_id)
    .bind(attempt.key)
    .fetch_optional(&mut *conn)
    .await?;

    Ok(stored.map(|(request_hash, record_id)| Stored {
        request_hash,
        record_id,
    }))
}

/// The first statement of the record's transaction: a concurrent claim of the same key waits
/// here, holding no other lock, until this transaction ends. A key already saved is
/// `RepositoryError::Conflict(CLAIMED)`.
pub async fn claim(
    conn: &mut PgConnection,
    table: &'static str,
    attempt: &Attempt,
    record_id: Uuid,
) -> Result<(), RepositoryError> {
    check_table(table)?;

    let result = sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO {table}
           (company_id, caller_kind, caller_id, key, request_hash, record_id, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, now())
         ON CONFLICT (company_id, caller_kind, caller_id, key) DO NOTHING"
    )))
    .bind(attempt.company_id)
    .bind(attempt.caller_kind)
    .bind(attempt.caller_id)
    .bind(attempt.key)
    .bind(&attempt.request_hash)
    .bind(record_id)
    .execute(&mut *conn)
    .await?;

    if result.rows_affected() == 1 {
        Ok(())
    } else {
        Err(RepositoryError::Conflict(CLAIMED.to_string()))
    }
}

/// Deletes the keys older than 7 days, of every company, and returns how many.
pub async fn sweep(conn: &mut PgConnection, table: &'static str) -> Result<u64, RepositoryError> {
    check_table(table)?;

    let result = sqlx::query(AssertSqlSafe(format!(
        "DELETE FROM {table} WHERE created_at < now() - interval '7 days'"
    )))
    .execute(&mut *conn)
    .await?;

    Ok(result.rows_affected())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::time::Duration;

    use sqlx::PgPool;
    use tokio::sync::Barrier;

    use super::*;
    use crate::actor::Actor;
    use crate::error::{DomainError, UseCaseError};
    use crate::idempotency::{Outcome, RequestKey, once};

    const TABLE: &str = "testing.write_idempotency";

    async fn create_tables(pool: &PgPool) {
        sqlx::raw_sql(
            "CREATE SCHEMA testing;
             CREATE TABLE testing.write_idempotency (
               company_id   UUID NOT NULL,
               caller_kind  TEXT NOT NULL CHECK (caller_kind IN ('user', 'integration')),
               caller_id    UUID NOT NULL,
               key          UUID NOT NULL,
               request_hash TEXT NOT NULL CHECK (request_hash ~ '^[0-9a-f]{64}$'),
               record_id    UUID NOT NULL,
               created_at   TIMESTAMPTZ NOT NULL,
               PRIMARY KEY (company_id, caller_kind, caller_id, key)
             );
             CREATE TABLE testing.records (id UUID PRIMARY KEY);",
        )
        .execute(pool)
        .await
        .unwrap();
    }

    fn request(body: char) -> RequestKey {
        RequestKey {
            key: Uuid::now_v7(),
            request_hash: body.to_string().repeat(64),
        }
    }

    fn user(user_id: Uuid, company_id: Uuid) -> Actor {
        Actor::user(None, user_id, company_id, false, BTreeSet::new())
    }

    fn attempt() -> Attempt {
        Attempt::new(&user(Uuid::now_v7(), Uuid::now_v7()), request('a')).unwrap()
    }

    async fn write(pool: &PgPool, attempt: &Attempt) -> Result<Uuid, UseCaseError> {
        let id = Uuid::now_v7();
        let mut tx = pool.begin().await.map_err(RepositoryError::from)?;
        claim(&mut tx, TABLE, attempt, id).await?;
        sqlx::query("INSERT INTO testing.records (id) VALUES ($1)")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(RepositoryError::from)?;
        tx.commit().await.map_err(RepositoryError::from)?;
        Ok(id)
    }

    async fn lookup(pool: &PgPool, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        find(&mut *pool.acquire().await?, TABLE, attempt).await
    }

    async fn register(pool: &PgPool, attempt: &Attempt) -> Result<Outcome<Uuid>, UseCaseError> {
        once(
            Some(attempt),
            |attempt| lookup(pool, attempt),
            write(pool, attempt),
        )
        .await
    }

    async fn register_after(
        pool: &PgPool,
        attempt: &Attempt,
        both_looked_up: &Barrier,
    ) -> Result<Outcome<Uuid>, UseCaseError> {
        once(Some(attempt), |attempt| lookup(pool, attempt), async {
            both_looked_up.wait().await;
            write(pool, attempt).await
        })
        .await
    }

    async fn records(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM testing.records")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn until_a_claim_waits(pool: &PgPool) {
        let waiting = async {
            while !sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS (SELECT 1 FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock')",
            )
            .fetch_one(pool)
            .await
            .unwrap()
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), waiting)
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_request_again_answers_the_first_record(pool: PgPool) {
        create_tables(&pool).await;
        let attempt = attempt();

        let Outcome::Saved(id) = register(&pool, &attempt).await.unwrap() else {
            panic!("the first request did not save");
        };

        assert_eq!(
            register(&pool, &attempt).await.unwrap(),
            Outcome::Replayed(id)
        );
        assert_eq!(records(&pool).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn two_equal_requests_at_once_save_one_record(pool: PgPool) {
        create_tables(&pool).await;
        let attempt = attempt();
        let both_looked_up = Barrier::new(2);
        let (first, second) = tokio::join!(
            register_after(&pool, &attempt, &both_looked_up),
            register_after(&pool, &attempt, &both_looked_up)
        );

        match (first.unwrap(), second.unwrap()) {
            (Outcome::Saved(saved), Outcome::Replayed(replayed))
            | (Outcome::Replayed(replayed), Outcome::Saved(saved)) => assert_eq!(saved, replayed),
            other => panic!("expected one saved and one replayed: {other:?}"),
        }
        assert_eq!(records(&pool).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn the_waiting_request_saves_when_the_first_rolls_back(pool: PgPool) {
        create_tables(&pool).await;
        let attempt = attempt();
        let mut first = pool.begin().await.unwrap();
        claim(&mut first, TABLE, &attempt, Uuid::now_v7())
            .await
            .unwrap();

        let (second, ()) = tokio::join!(register(&pool, &attempt), async {
            until_a_claim_waits(&pool).await;
            first.rollback().await.unwrap();
        });

        let Outcome::Saved(id) = second.unwrap() else {
            panic!("the second request did not save");
        };
        assert_eq!(
            lookup(&pool, &attempt).await.unwrap().unwrap().record_id,
            id
        );
        assert_eq!(records(&pool).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_claimed_key_is_a_conflict_with_its_own_name(pool: PgPool) {
        create_tables(&pool).await;
        let attempt = attempt();
        write(&pool, &attempt).await.unwrap();

        let error = write(&pool, &attempt).await.unwrap_err();

        assert!(matches!(
            error,
            UseCaseError::Repository(RepositoryError::Conflict(name)) if name == CLAIMED
        ));
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_key_with_another_body_is_refused_and_writes_nothing(pool: PgPool) {
        create_tables(&pool).await;
        let first = attempt();
        let other_body = Attempt {
            request_hash: "b".repeat(64),
            ..first.clone()
        };
        register(&pool, &first).await.unwrap();

        let error = register(&pool, &other_body).await.unwrap_err();

        assert!(matches!(
            error,
            UseCaseError::Domain(DomainError::Rule {
                code: "idempotency_key_reused",
                ..
            })
        ));
        assert_eq!(records(&pool).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_key_of_another_caller_or_company_is_independent(pool: PgPool) {
        create_tables(&pool).await;
        let (caller_id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
        let request = request('a');
        let actors = [
            user(caller_id, company_id),
            user(Uuid::now_v7(), company_id),
            user(caller_id, Uuid::now_v7()),
            Actor::integration(None, caller_id, company_id, BTreeSet::new()),
        ];

        for actor in &actors {
            let attempt = Attempt::new(actor, request.clone()).unwrap();
            assert!(matches!(
                register(&pool, &attempt).await.unwrap(),
                Outcome::Saved(_)
            ));
        }

        assert_eq!(records(&pool).await, 4);
    }

    #[sqlx::test(migrations = false)]
    async fn sweep_deletes_only_the_keys_older_than_seven_days(pool: PgPool) {
        create_tables(&pool).await;
        let (old, recent) = (attempt(), attempt());
        for (attempt, age) in [(&old, "7 days 1 hour"), (&recent, "6 days 23 hours")] {
            write(&pool, attempt).await.unwrap();
            sqlx::query(
                "UPDATE testing.write_idempotency SET created_at = now() - $2::text::interval
                 WHERE key = $1",
            )
            .bind(attempt.key)
            .bind(age)
            .execute(&pool)
            .await
            .unwrap();
        }

        let swept = sweep(&mut pool.acquire().await.unwrap(), TABLE)
            .await
            .unwrap();

        assert_eq!(swept, 1);
        assert!(lookup(&pool, &old).await.unwrap().is_none());
        assert!(lookup(&pool, &recent).await.unwrap().is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn rejects_a_table_name_that_is_not_schema_qualified(pool: PgPool) {
        let mut conn = pool.acquire().await.unwrap();
        let attempt = attempt();
        let table = "write_idempotency";

        let results = [
            find(&mut conn, table, &attempt).await.map(drop),
            claim(&mut conn, table, &attempt, Uuid::now_v7()).await,
            sweep(&mut conn, table).await.map(drop),
        ];

        for result in results {
            assert!(matches!(
                result,
                Err(RepositoryError::Unexpected(source))
                    if source.to_string() == "invalid table name: write_idempotency"
            ));
        }
    }
}
