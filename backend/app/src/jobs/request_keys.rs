use super::{AFTER_STARTUP, DAY, Job};

pub fn job() -> Job {
    Job::new("request_keys", AFTER_STARTUP, DAY, |pool, _| {
        Box::pin(async move {
            let swept = [
                inventory::sweep_write_idempotency(&pool).await,
                weighing::sweep_write_idempotency(&pool).await,
                farming::sweep_write_idempotency(&pool).await,
                party::sweep_write_idempotency(&pool).await,
                staff::sweep_write_idempotency(&pool).await,
                procurement::sweep_write_idempotency(&pool).await,
                tasks::sweep_write_idempotency(&pool).await,
                fiscal::sweep_write_idempotency(&pool).await,
                weighing::sweep_open_tickets(&pool).await,
            ]
            .into_iter()
            .sum::<Result<u64, _>>()?;
            Ok(usize::try_from(swept).unwrap_or(usize::MAX))
        })
    })
}

#[cfg(test)]
mod tests {
    use sqlx::{AssertSqlSafe, PgPool};

    use super::*;
    use crate::jobs::{Outcome, run_once};

    const TABLES: [&str; 8] = [
        "inventory.write_idempotency",
        "weighing.write_idempotency",
        "farming.write_idempotency",
        "party.write_idempotency",
        "staff.write_idempotency",
        "procurement.write_idempotency",
        "tasks.write_idempotency",
        "fiscal.write_idempotency",
    ];

    async fn old_and_recent_keys(pool: &PgPool) {
        inventory::migrate(pool).await.unwrap();
        weighing::migrate(pool).await.unwrap();
        farming::migrate(pool).await.unwrap();
        party::migrate(pool).await.unwrap();
        staff::migrate(pool).await.unwrap();
        procurement::migrate(pool).await.unwrap();
        tasks::migrate(pool).await.unwrap();
        fiscal::migrate(pool).await.unwrap();
        for table in TABLES {
            for age in ["7 days 1 hour", "6 days 23 hours"] {
                sqlx::query(AssertSqlSafe(format!(
                    "INSERT INTO {table}
                       (company_id, caller_kind, caller_id, key, request_hash, record_id, created_at)
                     VALUES (gen_random_uuid(), 'user', gen_random_uuid(), gen_random_uuid(),
                             repeat('a', 64), gen_random_uuid(), now() - $1::text::interval)"
                )))
                .bind(age)
                .execute(pool)
                .await
                .unwrap();
            }
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_module_that_fails_does_not_keep_the_others_waiting(pool: PgPool) {
        old_and_recent_keys(&pool).await;
        sqlx::query("DROP TABLE inventory.write_idempotency")
            .execute(&pool)
            .await
            .unwrap();

        let outcome = run_once(&pool, &job()).await;

        assert_eq!(outcome, Outcome::Failed);
        assert_only_recent_keys(&pool, &TABLES[1..]).await;
    }

    #[sqlx::test(migrations = false)]
    async fn forgets_the_keys_of_each_module_older_than_seven_days(pool: PgPool) {
        old_and_recent_keys(&pool).await;

        let outcome = run_once(&pool, &job()).await;

        assert_eq!(outcome, Outcome::Ran(8));
        assert_only_recent_keys(&pool, &TABLES).await;
    }

    async fn assert_only_recent_keys(pool: &PgPool, tables: &[&str]) {
        for table in tables {
            let recent: Vec<bool> = sqlx::query_scalar(AssertSqlSafe(format!(
                "SELECT created_at > now() - interval '7 days' FROM {table}"
            )))
            .fetch_all(pool)
            .await
            .unwrap();
            assert_eq!(recent, [true], "{table}");
        }
    }
}
