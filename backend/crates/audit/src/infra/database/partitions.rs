use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use sqlx::{AssertSqlSafe, PgConnection};

use super::corrupt;
use crate::enterprise::value_objects::month::Month;

const PARTITIONS_LOCK: i64 = 0x6175_6469_745f_7061;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Partitioned {
    RequestRecords,
    ChangeRecords,
}

impl Partitioned {
    pub const ALL: [Partitioned; 2] = [Partitioned::RequestRecords, Partitioned::ChangeRecords];

    fn table(&self) -> &'static str {
        match self {
            Partitioned::RequestRecords => "audit.request_records",
            Partitioned::ChangeRecords => "audit.change_records",
        }
    }

    pub fn partition(&self, month: Month) -> String {
        format!("{}_{:04}_{:02}", self.table(), month.year(), month.month())
    }
}

pub async fn ensure_for(
    conn: &mut PgConnection,
    table: Partitioned,
    at: DateTime<Utc>,
) -> Result<bool, RepositoryError> {
    ensure(conn, table, Month::of(at)).await
}

pub async fn ensure(
    conn: &mut PgConnection,
    table: Partitioned,
    month: Month,
) -> Result<bool, RepositoryError> {
    let partition = table.partition(month);
    if exists(conn, &partition).await? {
        return Ok(false);
    }
    sqlx::query("SET LOCAL lock_timeout = '5s'")
        .execute(&mut *conn)
        .await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(PARTITIONS_LOCK)
        .execute(&mut *conn)
        .await?;
    if exists(conn, &partition).await? {
        return Ok(false);
    }

    let start = month.start().map_err(corrupt)?.to_rfc3339();
    let end = month.end().map_err(corrupt)?.to_rfc3339();
    sqlx::query(AssertSqlSafe(format!(
        "CREATE TABLE IF NOT EXISTS {partition} PARTITION OF {table}
         FOR VALUES FROM ('{start}') TO ('{end}')",
        table = table.table(),
    )))
    .execute(&mut *conn)
    .await?;
    Ok(true)
}

async fn exists(conn: &mut PgConnection, partition: &str) -> Result<bool, RepositoryError> {
    let (schema, name) = partition.split_once('.').unwrap_or(("public", partition));
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM pg_catalog.pg_class c
           JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
           WHERE n.nspname = $1 AND c.relname = $2
         )",
    )
    .bind(schema)
    .bind(name)
    .fetch_one(&mut *conn)
    .await?)
}
