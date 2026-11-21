use async_trait::async_trait;
use chrono::{Months, NaiveDate};
use shared_kernel::RepositoryError;
use sqlx::PgPool;

use crate::application::repositories::traits::partition_repository::{
    PartitionRepository, PartitionedTable,
};

pub(crate) struct PgPartitionRepository {
    pool: PgPool,
}

impl PgPartitionRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PartitionRepository for PgPartitionRepository {
    async fn existing(&self) -> Result<Vec<String>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT child.relname::text \
             FROM pg_inherits i \
             JOIN pg_class child ON child.oid = i.inhrelid \
             JOIN pg_class parent ON parent.oid = i.inhparent \
             JOIN pg_namespace n ON n.oid = parent.relnamespace \
             WHERE n.nspname = 'audit' AND parent.relname IN ('request_records', 'change_records')",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    async fn create(
        &self,
        table: PartitionedTable,
        month: NaiveDate,
    ) -> Result<(), RepositoryError> {
        let end = month
            .checked_add_months(Months::new(1))
            .ok_or_else(|| RepositoryError::Unexpected("partition month out of range".into()))?;
        let sql = format!(
            "CREATE TABLE IF NOT EXISTS audit.{name} PARTITION OF audit.{table} \
             FOR VALUES FROM ('{start} 00:00:00+00') TO ('{end} 00:00:00+00')",
            name = table.partition_name(month),
            table = table.as_str(),
            start = month.format("%Y-%m-%d"),
            end = end.format("%Y-%m-%d"),
        );
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
}
