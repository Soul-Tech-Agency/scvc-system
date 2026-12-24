use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::{ActionPerformed, EmployeeTerminated, EventEnvelope};
use shared_kernel::{Actor, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::application::repositories::traits::termination_repository::TerminationRepository;
use crate::enterprise::value_objects::calendar::date_of;

/// Another record of the company, not removed, linked to the same account as `e` keeps the access
/// after `e`'s last day: one admitted after it, or one still active on the day `$1` (Brasília).
/// The partner may be another one (a former employee who came back as a contractor).
macro_rules! access_kept {
    () => {
        "EXISTS (
           SELECT 1 FROM staff.employees other
           WHERE other.company_id = e.company_id AND other.user_id = e.user_id
             AND other.id <> e.id AND other.deleted_at IS NULL
             AND (other.admitted_on > e.terminated_on
                  OR other.terminated_on IS NULL OR other.terminated_on >= $1))"
    };
}
pub(super) use access_kept;

/// The terminations to publish on the day `$1` (Brasília): in effect, not published, and without
/// another record that keeps the access. While that record exists the termination waits: it is
/// published when the record is removed or unlinked.
macro_rules! due {
    () => {
        concat!(
            "e.deleted_at IS NULL AND e.terminated_on < $1
             AND e.termination_published_at IS NULL AND NOT ",
            access_kept!()
        )
    };
}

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
    let marked: Option<(NaiveDate, Option<Uuid>)> = sqlx::query_as(concat!(
        "UPDATE staff.employees e SET termination_published_at = $4
         WHERE e.id = $3 AND e.company_id = $2 AND ",
        due!(),
        " RETURNING e.terminated_on, e.user_id"
    ))
    .bind(date_of(now))
    .bind(company_id)
    .bind(employee_id)
    .bind(now)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((terminated_on, user_id)) = marked else {
        return Ok(false);
    };
    let event = EventEnvelope::new(
        origin,
        &EmployeeTerminated {
            company_id,
            employee_id,
            user_id,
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
        Ok(sqlx::query_scalar(concat!(
            "SELECT DISTINCT e.company_id FROM staff.employees e WHERE ",
            due!(),
            " ORDER BY e.company_id"
        ))
        .bind(today)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn unpublished(
        &self,
        company_id: Uuid,
        today: NaiveDate,
    ) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(concat!(
            "SELECT e.id FROM staff.employees e WHERE e.company_id = $2 AND ",
            due!(),
            " ORDER BY e.id"
        ))
        .bind(today)
        .bind(company_id)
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
