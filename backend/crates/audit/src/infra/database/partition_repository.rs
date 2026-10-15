use async_trait::async_trait;
use shared_kernel::RepositoryError;
use sqlx::PgPool;

use super::partitions::{self, Partitioned};
use crate::application::repositories::traits::partition_repository::PartitionRepository;
use crate::enterprise::value_objects::month::Month;

pub struct PgPartitionRepository {
    pool: PgPool,
}

impl PgPartitionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PartitionRepository for PgPartitionRepository {
    async fn ensure(&self, months: &[Month]) -> Result<usize, RepositoryError> {
        let mut created = 0;
        for month in months {
            for table in Partitioned::ALL {
                let mut tx = self.pool.begin().await?;
                if partitions::ensure(&mut tx, table, *month).await? {
                    created += 1;
                }
                tx.commit().await?;
            }
        }
        Ok(created)
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Utc};

    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::repositories::traits::request_record_repository::RequestRecordRepository;
    use crate::application::usecases::fixtures::{inbox, request_record};
    use crate::infra::database::request_record_repository::PgRequestRecordRepository;
    use crate::infra::database::testing::migrate;

    async fn partitions_of(pool: &PgPool, table: &str) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT c.relname::text FROM pg_inherits i
             JOIN pg_class c ON c.oid = i.inhrelid
             JOIN pg_class p ON p.oid = i.inhparent
             JOIN pg_namespace n ON n.oid = p.relnamespace
             WHERE n.nspname = 'audit' AND p.relname = $1
             ORDER BY c.relname",
        )
        .bind(table)
        .fetch_all(pool)
        .await
        .unwrap()
    }

    fn months(text: &str) -> Vec<Month> {
        Month::of(text.parse::<DateTime<Utc>>().unwrap()).and_following(2)
    }

    #[sqlx::test(migrations = false)]
    async fn creates_a_partition_of_each_table_per_month_once(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgPartitionRepository::new(pool.clone());

        let created = repository
            .ensure(&months("2026-11-15T00:00:00Z"))
            .await
            .unwrap();
        let again = repository
            .ensure(&months("2026-11-15T00:00:00Z"))
            .await
            .unwrap();

        assert_eq!(created, 6);
        assert_eq!(again, 0);
        for table in ["request_records", "change_records"] {
            assert_eq!(
                partitions_of(&pool, table).await,
                [
                    format!("{table}_2026_11"),
                    format!("{table}_2026_12"),
                    format!("{table}_2027_01"),
                ]
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn runs_at_the_same_time_create_each_partition_once(pool: PgPool) {
        migrate(&pool).await;
        let months = months("2026-11-15T00:00:00Z");
        let runs: Vec<_> = (0..3)
            .map(|_| {
                let repository = PgPartitionRepository::new(pool.clone());
                let months = months.clone();
                tokio::spawn(async move { repository.ensure(&months).await.unwrap() })
            })
            .collect();

        let mut created = 0;
        for run in runs {
            created += run.await.unwrap();
        }

        assert!(created >= 6, "{created}");
        for table in ["request_records", "change_records"] {
            assert_eq!(
                partitions_of(&pool, table).await,
                [
                    format!("{table}_2026_11"),
                    format!("{table}_2026_12"),
                    format!("{table}_2027_01"),
                ]
            );
        }
        assert_eq!(
            PgPartitionRepository::new(pool.clone())
                .ensure(&months)
                .await
                .unwrap(),
            0
        );
    }

    #[sqlx::test(migrations = false)]
    async fn registers_in_a_month_without_partition_and_the_job_do_not_fail_each_other(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let at: DateTime<Utc> = "2027-02-10T12:00:00Z".parse().unwrap();
        let mut tasks = Vec::new();
        for _ in 0..2 {
            let repository = PgPartitionRepository::new(pool.clone());
            tasks.push(tokio::spawn(async move {
                repository
                    .ensure(&Month::of(at).and_following(2))
                    .await
                    .unwrap();
            }));
        }
        for _ in 0..6 {
            let repository = PgRequestRecordRepository::new(pool.clone());
            tasks.push(tokio::spawn(async move {
                repository
                    .register(
                        request_record(None, CallerKind::Anonymous, at),
                        Utc::now(),
                        &inbox(),
                    )
                    .await
                    .unwrap();
            }));
        }
        for task in tasks {
            task.await.unwrap();
        }

        let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM audit.request_records")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(stored, 6);
        for table in ["request_records", "change_records"] {
            assert_eq!(
                partitions_of(&pool, table).await,
                [
                    format!("{table}_2027_02"),
                    format!("{table}_2027_03"),
                    format!("{table}_2027_04"),
                ]
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_partition_holds_its_whole_utc_month_and_nothing_else(pool: PgPool) {
        migrate(&pool).await;
        PgPartitionRepository::new(pool.clone())
            .ensure(&[Month::of("2026-10-15T00:00:00Z".parse().unwrap())])
            .await
            .unwrap();

        let mut conn = pool.acquire().await.unwrap();
        sqlx::query("SET TIME ZONE 'UTC'")
            .execute(&mut *conn)
            .await
            .unwrap();
        let bounds: String = sqlx::query_scalar(
            "SELECT pg_get_expr(relpartbound, oid) FROM pg_class
             WHERE relname = 'change_records_2026_10'",
        )
        .fetch_one(&mut *conn)
        .await
        .unwrap();

        assert_eq!(
            bounds,
            "FOR VALUES FROM ('2026-10-01 00:00:00+00') TO ('2026-11-01 00:00:00+00')"
        );
    }
}
