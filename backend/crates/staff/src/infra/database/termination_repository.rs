use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::{ActionPerformed, EmployeeTerminated, EventEnvelope};
use shared_kernel::{Actor, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::application::repositories::traits::termination_repository::TerminationRepository;
use crate::enterprise::value_objects::calendar::date_of;

/// Publishes the employee's termination once it is in effect, on a transaction the caller owns.
/// The `UPDATE` takes the row's lock and decides on the row as it is then, so of two callers at
/// the same time only one publishes. The version stays: the mark is no change of his record.
pub(crate) async fn publish_in(
    conn: &mut PgConnection,
    company_id: Uuid,
    employee_id: Uuid,
    origin: &Actor,
    now: DateTime<Utc>,
) -> Result<bool, RepositoryError> {
    let marked: Option<(NaiveDate, Option<Uuid>)> = sqlx::query_as(
        "UPDATE staff.employees SET termination_published_at = $3
         WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL AND terminated_on < $4
           AND termination_published_at IS NULL
         RETURNING terminated_on, user_id",
    )
    .bind(employee_id)
    .bind(company_id)
    .bind(now)
    .bind(date_of(now))
    .fetch_optional(&mut *conn)
    .await?;
    let Some((terminated_on, user_id)) = marked else {
        return Ok(false);
    };
    let rehired_with_the_account: bool = sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM staff.employees e
           JOIN staff.employees later
             ON later.company_id = e.company_id AND later.partner_id = e.partner_id
            AND later.user_id = e.user_id AND later.id <> e.id
            AND later.deleted_at IS NULL AND later.admitted_on > e.terminated_on
           WHERE e.id = $1 AND e.company_id = $2)",
    )
    .bind(employee_id)
    .bind(company_id)
    .fetch_one(&mut *conn)
    .await?;
    let event = EventEnvelope::new(
        origin,
        &EmployeeTerminated {
            company_id,
            employee_id,
            user_id: user_id.filter(|_| !rehired_with_the_account),
            terminated_on,
        },
    );
    outbox::enqueue_events(conn, &[event]).await?;
    Ok(true)
}

pub struct PgTerminationRepository {
    pool: PgPool,
}

impl PgTerminationRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl TerminationRepository for PgTerminationRepository {
    async fn companies(&self, today: NaiveDate) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT company_id FROM staff.employees
             WHERE deleted_at IS NULL AND terminated_on < $1 AND termination_published_at IS NULL
             ORDER BY company_id",
        )
        .bind(today)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn unpublished(
        &self,
        company_id: Uuid,
        today: NaiveDate,
    ) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT id FROM staff.employees
             WHERE company_id = $1 AND deleted_at IS NULL AND terminated_on < $2
               AND termination_published_at IS NULL
             ORDER BY id",
        )
        .bind(company_id)
        .bind(today)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn publish(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let published = publish_in(&mut tx, company_id, employee_id, origin, now).await?;
        tx.commit().await?;
        Ok(published)
    }

    async fn record_run(&self, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        outbox::enqueue(&mut conn, action, &[]).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
