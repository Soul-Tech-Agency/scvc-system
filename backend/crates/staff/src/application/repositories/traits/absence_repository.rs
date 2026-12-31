use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use super::work_schedule_repository::ExpectedHoursRead;
use crate::enterprise::entities::absence::Absence;

/// The writes run under the employee's lock, as the schedules': anything else than `read` is a
/// conflict.
#[async_trait]
pub trait AbsenceRepository: Send + Sync {
    /// Those not removed, by employee and first day.
    async fn of_employees(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
    ) -> Result<Vec<Absence>, RepositoryError>;

    /// `None` too when it was removed.
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Absence>, RepositoryError>;

    async fn register(
        &self,
        absence: &Absence,
        created_by: Uuid,
        read: &ExpectedHoursRead,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn remove(
        &self,
        absence: &Absence,
        removed_by: Uuid,
        read: &ExpectedHoursRead,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
