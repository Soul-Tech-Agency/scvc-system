use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::time_sheet_closing::TimeSheetClosing;
use crate::enterprise::value_objects::month::Month;

/// The employee's punches as they were when his sheet was read: any punch recorded, changed, or
/// disregarded since gives another value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PunchesRead {
    pub count: i64,
    pub versions: i64,
}

#[async_trait]
pub trait TimeSheetClosingRepository: Send + Sync {
    async fn open_of(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
    ) -> Result<Vec<TimeSheetClosing>, RepositoryError>;

    async fn find_open(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        month: Month,
    ) -> Result<Option<TimeSheetClosing>, RepositoryError>;

    /// Those since `since` made by the user linked to the employee, reopened or not, newest first.
    async fn own_closings(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<TimeSheetClosing>, RepositoryError>;

    async fn punches_read(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<PunchesRead, RepositoryError>;

    /// `read` is taken before the sheet that was checked; under the employee's lock, which every
    /// punch write takes too, another value is a conflict.
    async fn register(
        &self,
        closing: &TimeSheetClosing,
        read: PunchesRead,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(
        &self,
        closing: &TimeSheetClosing,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
