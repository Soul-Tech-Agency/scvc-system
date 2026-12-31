use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{DomainError, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use super::open_month::ensure_open;
use crate::application::ports::closed_months::ClosedMonths;
#[cfg(test)]
use crate::application::ports::fakes::closed_months::FakeClosedMonths;
use crate::application::repositories::traits::allocation_repository::AllocationRepository;
use crate::enterprise::entities::allocation::{Allocation, AllocationSplit, Share};
use crate::enterprise::value_objects::competence::Competence;

pub struct PgAllocationRepository {
    pool: PgPool,
    closed_months: Arc<dyn ClosedMonths>,
}

impl PgAllocationRepository {
    pub fn new(pool: PgPool, closed_months: Arc<dyn ClosedMonths>) -> Self {
        Self {
            pool,
            closed_months,
        }
    }

    #[cfg(test)]
    pub fn with_open_months(pool: PgPool) -> Self {
        Self::new(pool, Arc::new(FakeClosedMonths::default()))
    }
}

#[derive(sqlx::FromRow)]
struct AllocationRow {
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    scope: String,
    valid_from: NaiveDate,
    origin: String,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    superseded_at: Option<DateTime<Utc>>,
}

pub(super) async fn insert_shares(
    conn: &mut PgConnection,
    allocation: &Allocation,
) -> Result<(), RepositoryError> {
    let centers: Vec<Uuid> = allocation
        .split()
        .shares()
        .iter()
        .map(|share| share.cost_center_id)
        .collect();
    let shares: Vec<i32> = allocation
        .split()
        .shares()
        .iter()
        .map(|share| share.share)
        .collect();
    sqlx::query(
        "INSERT INTO payroll.allocation_shares (company_id, allocation_id, cost_center_id, share)
         SELECT $1, $2, cost_center_id, share FROM unnest($3::uuid[], $4::int[]) AS s (cost_center_id, share)",
    )
    .bind(allocation.company_id())
    .bind(allocation.id())
    .bind(&centers)
    .bind(&shares)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert(conn: &mut PgConnection, allocation: &Allocation) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO payroll.allocations (id, company_id, employee_id, scope, valid_from, origin, created_by, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(allocation.id())
    .bind(allocation.company_id())
    .bind(allocation.employee_id())
    .bind(allocation.scope().as_str())
    .bind(allocation.valid_from().first_day())
    .bind(allocation.origin().as_str())
    .bind(allocation.created_by())
    .bind(allocation.created_at())
    .execute(&mut *conn)
    .await?;
    insert_shares(conn, allocation).await
}

fn restore(row: AllocationRow, shares: Vec<Share>) -> Result<Allocation, DomainError> {
    Ok(Allocation::restore(
        row.id,
        row.company_id,
        row.employee_id,
        row.scope.parse()?,
        Competence::new("valid_from", row.valid_from)?,
        row.origin.parse()?,
        AllocationSplit::new(shares)?,
        row.created_by,
        row.created_at,
        row.superseded_at,
    ))
}

fn sum_violation(error: sqlx::Error) -> RepositoryError {
    match error
        .as_database_error()
        .and_then(|database| database.constraint())
    {
        Some("allocation_shares_total") => {
            RepositoryError::Conflict("allocation_shares_total".to_string())
        }
        _ => error.into(),
    }
}

#[async_trait]
impl AllocationRepository for PgAllocationRepository {
    async fn list(
        &self,
        company_id: Uuid,
        employee_ids: Option<&[Uuid]>,
    ) -> Result<Vec<Allocation>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let rows: Vec<AllocationRow> = sqlx::query_as(
            "SELECT id, company_id, employee_id, scope, valid_from, origin, created_by, created_at, superseded_at
             FROM payroll.allocations
             WHERE company_id = $1 AND superseded_at IS NULL AND ($2::uuid[] IS NULL OR employee_id = ANY($2))
             ORDER BY employee_id, valid_from, id",
        )
        .bind(company_id)
        .bind(employee_ids)
        .fetch_all(&mut *conn)
        .await?;
        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let shares: Vec<(Uuid, Uuid, i32)> = sqlx::query_as(
            "SELECT allocation_id, cost_center_id, share FROM payroll.allocation_shares
             WHERE company_id = $1 AND allocation_id = ANY($2)",
        )
        .bind(company_id)
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await?;
        let mut by_allocation: HashMap<Uuid, Vec<Share>> = HashMap::new();
        for (allocation_id, cost_center_id, share) in shares {
            by_allocation.entry(allocation_id).or_default().push(Share {
                cost_center_id,
                share,
            });
        }
        rows.into_iter()
            .map(|row| {
                let shares = by_allocation.remove(&row.id).unwrap_or_default();
                restore(row, shares).map_err(corrupt)
            })
            .collect()
    }

    async fn set(
        &self,
        allocations: &[Allocation],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let periods: BTreeSet<(Uuid, NaiveDate)> = allocations
            .iter()
            .map(|allocation| (allocation.company_id(), allocation.valid_from().first_day()))
            .collect();
        for (company_id, month) in periods {
            ensure_open(&mut tx, self.closed_months.as_ref(), company_id, month).await?;
        }
        for allocation in allocations {
            sqlx::query(
                "UPDATE payroll.allocations SET superseded_at = $5
                 WHERE company_id = $1 AND employee_id = $2 AND scope = $3 AND valid_from = $4
                   AND superseded_at IS NULL",
            )
            .bind(allocation.company_id())
            .bind(allocation.employee_id())
            .bind(allocation.scope().as_str())
            .bind(allocation.valid_from().first_day())
            .bind(allocation.created_at())
            .execute(&mut *tx)
            .await?;
            insert(&mut tx, allocation).await?;
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await.map_err(sum_violation)?;
        Ok(())
    }

    async fn clear_month(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        competence: Competence,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        ensure_open(
            &mut tx,
            self.closed_months.as_ref(),
            company_id,
            competence.first_day(),
        )
        .await?;
        let cleared = sqlx::query(
            "UPDATE payroll.allocations SET superseded_at = now()
             WHERE company_id = $1 AND employee_id = $2 AND scope = 'month' AND valid_from = $3
               AND superseded_at IS NULL",
        )
        .bind(company_id)
        .bind(employee_id)
        .bind(competence.first_day())
        .execute(&mut *tx)
        .await?;
        if cleared.rows_affected() == 0 {
            return Ok(false);
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }
}
