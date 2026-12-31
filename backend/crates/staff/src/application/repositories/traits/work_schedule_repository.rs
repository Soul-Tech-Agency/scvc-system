use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::absence::Absence;
use crate::enterprise::entities::work_schedule::WorkSchedule;
use crate::enterprise::value_objects::month::Month;

/// The employee's record, schedules, absences and closed months as they were when a change was
/// checked against them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExpectedHoursRead {
    pub employee_version: i64,
    pub schedules: Vec<WorkSchedule>,
    pub absences: Vec<Absence>,
    pub closed_months: Vec<Month>,
}

/// The last change of a schedule or of an absence, made by the user linked to its employee.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnExpectedChange {
    pub removed: bool,
    pub starts_on: NaiveDate,
    /// `None` for a schedule.
    pub ends_on: Option<NaiveDate>,
    pub changed_by: Uuid,
    pub changed_at: DateTime<Utc>,
}

/// The writes run under the employee's lock, which every closing and reopening takes too:
/// anything else than `read` is a conflict.
#[async_trait]
pub trait WorkScheduleRepository: Send + Sync {
    /// Those not removed, by employee and first day.
    async fn of_employees(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
    ) -> Result<Vec<WorkSchedule>, RepositoryError>;

    /// Of the schedules and of the absences, those since `since`, newest first.
    async fn own_changes(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<OwnExpectedChange>, RepositoryError>;

    /// In place of the one with the same first day, removed or not.
    async fn save(
        &self,
        schedule: &WorkSchedule,
        saved_by: Uuid,
        read: &ExpectedHoursRead,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn remove(
        &self,
        schedule: &WorkSchedule,
        removed_by: Uuid,
        read: &ExpectedHoursRead,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
