use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use uuid::Uuid;

use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::time_clock_invitation::TimeClockInvitation;

#[async_trait]
pub trait TimeClockInvitationRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Option<TimeClockInvitation>, RepositoryError>;

    /// Replaces the employee's invitation. A conflict when he was linked, terminated before
    /// `today`, or removed at the same time.
    async fn save(
        &self,
        invitation: &TimeClockInvitation,
        today: NaiveDate,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    /// Records that the account's name was shown.
    async fn record(&self, action: &ActionPerformed) -> Result<(), RepositoryError>;

    /// Saves the linked `employee` and deletes `invitation`, in one transaction. A conflict when
    /// the stored invitation is no longer this one, or the employee changed.
    async fn release(
        &self,
        employee: &Employee,
        invitation: &TimeClockInvitation,
        action: &ActionPerformed,
        event: &EventEnvelope,
    ) -> Result<(), RepositoryError>;

    /// Deletes the invitations that are no longer valid, and those of an employee linked,
    /// terminated before `today`, or removed.
    async fn delete_stale(
        &self,
        now: DateTime<Utc>,
        today: NaiveDate,
    ) -> Result<u64, RepositoryError>;
}
