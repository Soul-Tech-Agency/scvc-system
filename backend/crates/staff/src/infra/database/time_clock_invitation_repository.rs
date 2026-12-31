use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::value_objects::Phone;
use shared_kernel::{RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::employee_repository::update_employee;
use super::salary_ledger_repository::into_repository;
use super::{conflict, corrupt, lock_employee};
use crate::application::repositories::traits::time_clock_invitation_repository::TimeClockInvitationRepository;
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::time_clock_invitation::TimeClockInvitation;

const TABLE: &str = "staff.time_clock_invitations";

pub struct PgTimeClockInvitationRepository {
    pool: PgPool,
}

impl PgTimeClockInvitationRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl TimeClockInvitationRepository for PgTimeClockInvitationRepository {
    async fn find(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Option<TimeClockInvitation>, RepositoryError> {
        let row: Option<(String, Uuid, DateTime<Utc>)> = sqlx::query_as(
            "SELECT phone, invited_by, invited_at FROM staff.time_clock_invitations
             WHERE employee_id = $1 AND company_id = $2",
        )
        .bind(employee_id)
        .bind(company_id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|(phone, invited_by, invited_at)| {
            Ok(TimeClockInvitation::restore(
                employee_id,
                company_id,
                Phone::new(&phone).map_err(corrupt)?,
                invited_by,
                invited_at,
            ))
        })
        .transpose()
    }

    async fn save(
        &self,
        invitation: &TimeClockInvitation,
        today: NaiveDate,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_employee(&mut tx, invitation.company_id(), invitation.employee_id()).await?;
        let saved = sqlx::query(
            "INSERT INTO staff.time_clock_invitations
               (employee_id, company_id, phone, invited_by, invited_at)
             SELECT e.id, e.company_id, $3, $4, $5 FROM staff.employees e
             WHERE e.id = $1 AND e.company_id = $2 AND e.deleted_at IS NULL
               AND e.user_id IS NULL AND (e.terminated_on IS NULL OR e.terminated_on >= $6)
             ON CONFLICT (employee_id) DO UPDATE
             SET phone = EXCLUDED.phone, invited_by = EXCLUDED.invited_by,
                 invited_at = EXCLUDED.invited_at
             WHERE staff.time_clock_invitations.company_id = EXCLUDED.company_id",
        )
        .bind(invitation.employee_id())
        .bind(invitation.company_id())
        .bind(invitation.phone().as_str())
        .bind(invitation.invited_by())
        .bind(invitation.invited_at())
        .bind(today)
        .execute(&mut *tx)
        .await?;
        if saved.rows_affected() != 1 {
            return Err(conflict(TABLE));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn record(&self, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        outbox::enqueue(&mut conn, action, &[]).await?;
        Ok(())
    }

    async fn release(
        &self,
        employee: &Employee,
        invitation: &TimeClockInvitation,
        action: &ActionPerformed,
        event: &EventEnvelope,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_employee(&mut tx, employee.company_id(), employee.id()).await?;
        let deleted = sqlx::query(
            "DELETE FROM staff.time_clock_invitations
             WHERE employee_id = $1 AND company_id = $2 AND phone = $3 AND invited_at = $4",
        )
        .bind(employee.id())
        .bind(employee.company_id())
        .bind(invitation.phone().as_str())
        .bind(invitation.invited_at())
        .execute(&mut *tx)
        .await?;
        if deleted.rows_affected() != 1 {
            return Err(conflict(TABLE));
        }
        update_employee(&mut tx, employee)
            .await
            .map_err(into_repository)?;
        outbox::enqueue(&mut tx, action, std::slice::from_ref(event)).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn delete_stale(
        &self,
        now: DateTime<Utc>,
        today: NaiveDate,
    ) -> Result<u64, RepositoryError> {
        let deleted = sqlx::query(
            "DELETE FROM staff.time_clock_invitations i
             USING staff.employees e
             WHERE e.id = i.employee_id AND e.company_id = i.company_id
               AND (i.invited_at <= $1 OR e.user_id IS NOT NULL OR e.deleted_at IS NOT NULL
                    OR e.terminated_on < $2)",
        )
        .bind(TimeClockInvitation::valid_since(now))
        .bind(today)
        .execute(&self.pool)
        .await?;
        Ok(deleted.rows_affected())
    }
}
