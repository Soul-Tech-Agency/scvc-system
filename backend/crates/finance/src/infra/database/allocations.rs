use std::collections::HashMap;

use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use sqlx::{AssertSqlSafe, PgConnection};
use uuid::Uuid;

use super::{conflict, write_error};
use crate::enterprise::value_objects::allocation::{Allocation, AllocationSource, Allocations};

pub struct AllocationTable {
    pub table: &'static str,
    pub source_column: &'static str,
    pub target_column: &'static str,
}

pub const SALE_ALLOCATIONS: AllocationTable = AllocationTable {
    table: "sale_allocations",
    source_column: "sale_id",
    target_column: "contract_id",
};

pub const WITHDRAWAL_WAIVER_ALLOCATIONS: AllocationTable = AllocationTable {
    table: "withdrawal_waiver_allocations",
    source_column: "withdrawal_id",
    target_column: "service_contract_id",
};

#[derive(sqlx::FromRow)]
struct AllocationRow {
    id: Uuid,
    source_id: Uuid,
    target_id: Uuid,
    quantity: i64,
    position: i16,
    created_at: DateTime<Utc>,
    created_by: Option<Uuid>,
}

pub async fn load(
    conn: &mut PgConnection,
    table: &AllocationTable,
    company_id: Uuid,
    source_ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<Allocation>>, RepositoryError> {
    let sql = format!(
        "SELECT id, {source} AS source_id, {target} AS target_id, quantity, position,
                created_at, created_by
         FROM finance.{table}
         WHERE company_id = $1 AND {source} = ANY($2) AND ended_at IS NULL
         ORDER BY {source}, position",
        table = table.table,
        source = table.source_column,
        target = table.target_column,
    );
    let rows: Vec<AllocationRow> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(company_id)
        .bind(source_ids)
        .fetch_all(&mut *conn)
        .await?;
    let mut allocations: HashMap<Uuid, Vec<Allocation>> = HashMap::new();
    for row in rows {
        allocations
            .entry(row.source_id)
            .or_default()
            .push(Allocation::restore(
                row.id,
                row.target_id,
                row.quantity,
                row.position,
                row.created_at,
                row.created_by,
            ));
    }
    Ok(allocations)
}

pub async fn write<S: AllocationSource>(
    conn: &mut PgConnection,
    table: &AllocationTable,
    company_id: Uuid,
    source_id: Uuid,
    allocations: &Allocations<S>,
) -> Result<(), RepositoryError> {
    end(conn, table, company_id, source_id, allocations).await?;
    renumber(conn, table, company_id, source_id, allocations).await?;
    insert(conn, table, company_id, source_id, allocations).await
}

async fn end<S: AllocationSource>(
    conn: &mut PgConnection,
    table: &AllocationTable,
    company_id: Uuid,
    source_id: Uuid,
    allocations: &Allocations<S>,
) -> Result<(), RepositoryError> {
    let ended = allocations.ended();
    if ended.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = ended.iter().map(|end| end.id).collect();
    let ended_at: Vec<DateTime<Utc>> = ended.iter().map(|end| end.ended_at).collect();
    let ended_by: Vec<Option<Uuid>> = ended.iter().map(|end| end.ended_by).collect();
    let reasons: Vec<&str> = ended.iter().map(|end| end.reason.as_str()).collect();
    let notes: Vec<Option<&str>> = ended.iter().map(|end| end.note.as_deref()).collect();
    let sql = format!(
        "UPDATE finance.{table} a
         SET ended_at = e.ended_at, ended_by = e.ended_by, end_reason = e.reason,
             correction_note = e.note
         FROM unnest($3::uuid[], $4::timestamptz[], $5::uuid[], $6::text[], $7::text[])
           AS e (id, ended_at, ended_by, reason, note)
         WHERE a.id = e.id AND a.company_id = $1 AND a.{source} = $2 AND a.ended_at IS NULL",
        table = table.table,
        source = table.source_column,
    );
    let updated = sqlx::query(AssertSqlSafe(sql))
        .bind(company_id)
        .bind(source_id)
        .bind(&ids)
        .bind(&ended_at)
        .bind(&ended_by)
        .bind(&reasons)
        .bind(&notes)
        .execute(&mut *conn)
        .await
        .map_err(write_error)?;
    if updated.rows_affected() != ids.len() as u64 {
        return Err(conflict(table.table));
    }
    Ok(())
}

async fn renumber<S: AllocationSource>(
    conn: &mut PgConnection,
    table: &AllocationTable,
    company_id: Uuid,
    source_id: Uuid,
    allocations: &Allocations<S>,
) -> Result<(), RepositoryError> {
    let kept: Vec<&Allocation> = allocations.moved().collect();
    if kept.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = kept.iter().map(|allocation| allocation.id()).collect();
    let positions: Vec<i16> = kept
        .iter()
        .map(|allocation| allocation.position())
        .collect();
    let check = format!(
        "SELECT count(*) FROM finance.{table}
         WHERE company_id = $1 AND {source} = $2 AND id = ANY($3) AND ended_at IS NULL",
        table = table.table,
        source = table.source_column,
    );
    let found: i64 = sqlx::query_scalar(AssertSqlSafe(check))
        .bind(company_id)
        .bind(source_id)
        .bind(&ids)
        .fetch_one(&mut *conn)
        .await?;
    if found != ids.len() as i64 {
        return Err(conflict(table.table));
    }
    for step in ["a.position + 100", "d.position"] {
        let sql = format!(
            "UPDATE finance.{table} a SET position = {step}
             FROM unnest($3::uuid[], $4::smallint[]) AS d (id, position)
             WHERE a.id = d.id AND a.company_id = $1 AND a.{source} = $2
               AND a.ended_at IS NULL AND a.position <> d.position",
            table = table.table,
            source = table.source_column,
        );
        sqlx::query(AssertSqlSafe(sql))
            .bind(company_id)
            .bind(source_id)
            .bind(&ids)
            .bind(&positions)
            .execute(&mut *conn)
            .await
            .map_err(write_error)?;
    }
    Ok(())
}

async fn insert<S: AllocationSource>(
    conn: &mut PgConnection,
    table: &AllocationTable,
    company_id: Uuid,
    source_id: Uuid,
    allocations: &Allocations<S>,
) -> Result<(), RepositoryError> {
    let created: Vec<&Allocation> = allocations.created().collect();
    if created.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = created.iter().map(|allocation| allocation.id()).collect();
    let targets: Vec<Uuid> = created
        .iter()
        .map(|allocation| allocation.target_id())
        .collect();
    let quantities: Vec<i64> = created
        .iter()
        .map(|allocation| allocation.quantity())
        .collect();
    let positions: Vec<i16> = created
        .iter()
        .map(|allocation| allocation.position())
        .collect();
    let created_at: Vec<DateTime<Utc>> = created
        .iter()
        .map(|allocation| allocation.created_at())
        .collect();
    let created_by: Vec<Option<Uuid>> = created
        .iter()
        .map(|allocation| allocation.created_by())
        .collect();
    let sql = format!(
        "INSERT INTO finance.{table}
           (id, company_id, {source}, {target}, quantity, position, created_at, created_by)
         SELECT id, $1, $2, target_id, quantity, position, created_at, created_by
         FROM unnest($3::uuid[], $4::uuid[], $5::bigint[], $6::smallint[], $7::timestamptz[],
                     $8::uuid[])
           AS n (id, target_id, quantity, position, created_at, created_by)",
        table = table.table,
        source = table.source_column,
        target = table.target_column,
    );
    sqlx::query(AssertSqlSafe(sql))
        .bind(company_id)
        .bind(source_id)
        .bind(&ids)
        .bind(&targets)
        .bind(&quantities)
        .bind(&positions)
        .bind(&created_at)
        .bind(&created_by)
        .execute(&mut *conn)
        .await
        .map_err(write_error)?;
    Ok(())
}
