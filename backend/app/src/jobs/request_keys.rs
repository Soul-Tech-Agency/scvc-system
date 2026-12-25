use super::{AFTER_STARTUP, DAY, Job};

pub fn job() -> Job {
    Job::new("request_keys", AFTER_STARTUP, DAY, |pool, _| {
        Box::pin(async move {
            let swept = inventory::sweep_write_idempotency(&pool).await?
                + weighing::sweep_write_idempotency(&pool).await?
                + farming::sweep_write_idempotency(&pool).await?;
            Ok(usize::try_from(swept).unwrap_or(usize::MAX))
        })
    })
}

#[cfg(test)]
mod tests {
    use sqlx::{AssertSqlSafe, PgPool};

    use super::*;
    use crate::jobs::{Outcome, run_once};

    const TABLES: [&str; 3] = [
        "inventory.write_idempotency",
        "weighing.write_idempotency",
        "farming.write_idempotency",
    ];

    #[sqlx::test(migrations = false)]
    async fn forgets_the_keys_of_each_module_older_than_seven_days(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        weighing::migrate(&pool).await.unwrap();
        farming::migrate(&pool).await.unwrap();
        for table in TABLES {
            for age in ["7 days 1 hour", "6 days 23 hours"] {
                sqlx::query(AssertSqlSafe(format!(
                    "INSERT INTO {table}
                       (company_id, caller_kind, caller_id, key, request_hash, record_id, created_at)
                     VALUES (gen_random_uuid(), 'user', gen_random_uuid(), gen_random_uuid(),
                             repeat('a', 64), gen_random_uuid(), now() - $1::text::interval)"
                )))
                .bind(age)
                .execute(&pool)
                .await
                .unwrap();
            }
        }

        let outcome = run_once(&pool, &job()).await;

        assert!(matches!(outcome, Outcome::Ran(3)), "{outcome:?}");
        for table in TABLES {
            let recent: Vec<bool> = sqlx::query_scalar(AssertSqlSafe(format!(
                "SELECT created_at > now() - interval '7 days' FROM {table}"
            )))
            .fetch_all(&pool)
            .await
            .unwrap();
            assert_eq!(recent, [true], "{table}");
        }
    }
}
