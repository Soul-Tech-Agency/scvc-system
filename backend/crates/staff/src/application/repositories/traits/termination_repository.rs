use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError};
use uuid::Uuid;

/// The terminations in effect (`terminated_on` before Brasília's today) of records not removed,
/// whose `EmployeeTerminated` was not published yet. While another record keeps the
/// access (`EmployeeRepository::keeping_access`), the termination waits: it is due when that
/// record ends, or is removed or unlinked.
#[async_trait]
pub trait TerminationRepository: Send + Sync {
    async fn companies(&self, today: NaiveDate) -> Result<Vec<Uuid>, RepositoryError>;

    async fn unpublished(
        &self,
        company_id: Uuid,
        today: NaiveDate,
    ) -> Result<Vec<Uuid>, RepositoryError>;

    /// Under the employee row's lock, checks again that his termination is in effect and
    /// unpublished, marks it and publishes `EmployeeTerminated`, in one transaction.
    /// `Ok(false)` when there is nothing to publish any more.
    async fn publish(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        origin: &Actor,
        now: DateTime<Utc>,
    ) -> Result<bool, RepositoryError>;

    async fn record_run(&self, action: &ActionPerformed) -> Result<(), RepositoryError>;
}
