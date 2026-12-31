use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::absence::Absence;
use crate::enterprise::entities::time_sheet_closing::TimeSheetClosing;
use crate::enterprise::entities::work_schedule::WorkSchedule;
use crate::enterprise::value_objects::month::Month;

/// What makes the employee's sheet, as it was when the sheet was read: any punch recorded, changed,
/// or disregarded since, and any change of his record, schedules or absences, gives another value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetRead {
    /// `None` without such an employee in the company.
    pub employee_version: Option<i64>,
    pub punches: i64,
    pub punch_versions: i64,
    pub schedules: Vec<WorkSchedule>,
    pub absences: Vec<Absence>,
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

    async fn sheet_read(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<SheetRead, RepositoryError>;

    /// `read` is taken before the employee and the sheet that were checked; under his lock, which
    /// every write of his record, punches, schedules and absences takes too, another value is a
    /// conflict.
    async fn register(
        &self,
        closing: &TimeSheetClosing,
        read: SheetRead,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(
        &self,
        closing: &TimeSheetClosing,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
