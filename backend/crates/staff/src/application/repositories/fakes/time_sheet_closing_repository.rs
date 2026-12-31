use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use super::store::{FakeStore, conflict};
use crate::application::repositories::traits::absence_repository::AbsenceRepository;
use crate::application::repositories::traits::time_punch_repository::OWN_CHANGES_MAX;
use crate::application::repositories::traits::time_sheet_closing_repository::{
    SheetRead, TimeSheetClosingRepository,
};
use crate::application::repositories::traits::work_schedule_repository::WorkScheduleRepository;
use crate::enterprise::entities::time_sheet_closing::TimeSheetClosing;
use crate::enterprise::value_objects::month::Month;

#[async_trait]
impl TimeSheetClosingRepository for FakeStore {
    async fn open_of(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
    ) -> Result<Vec<TimeSheetClosing>, RepositoryError> {
        Ok(self
            .closings()
            .into_iter()
            .filter(|closing| {
                closing.company_id() == company_id
                    && employee_ids.contains(&closing.employee_id())
                    && !closing.is_reopened()
            })
            .collect())
    }

    async fn find_open(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        month: Month,
    ) -> Result<Option<TimeSheetClosing>, RepositoryError> {
        Ok(self
            .open_of(company_id, &[employee_id])
            .await?
            .into_iter()
            .find(|closing| closing.month() == month))
    }

    async fn own_closings(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<TimeSheetClosing>, RepositoryError> {
        let mut own: Vec<TimeSheetClosing> = self
            .closings()
            .into_iter()
            .filter(|closing| {
                closing.company_id() == company_id
                    && closing.created_at() >= since
                    && self.is_user_of(closing.employee_id(), closing.closed_by())
            })
            .collect();
        own.sort_by_key(|closing| std::cmp::Reverse((closing.created_at(), closing.id())));
        own.truncate(OWN_CHANGES_MAX);
        Ok(own)
    }

    async fn sheet_read(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
    ) -> Result<SheetRead, RepositoryError> {
        let ids = [employee_id];
        let versions: Vec<i64> = self
            .punches()
            .iter()
            .filter(|punch| punch.company_id() == company_id && punch.employee_id() == employee_id)
            .map(|punch| punch.version())
            .collect();
        Ok(SheetRead {
            employee_version: self
                .employee(employee_id)
                .filter(|employee| employee.company_id() == company_id)
                .map(|employee| employee.version()),
            punches: versions.len() as i64,
            punch_versions: versions.iter().sum(),
            schedules: WorkScheduleRepository::of_employees(self, company_id, &ids).await?,
            absences: AbsenceRepository::of_employees(self, company_id, &ids).await?,
        })
    }

    async fn register(
        &self,
        closing: &TimeSheetClosing,
        read: SheetRead,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        if !self.employee_is_live(closing.company_id(), closing.employee_id()) {
            return Err(conflict("staff.employees"));
        }
        let now = self
            .sheet_read(closing.company_id(), closing.employee_id())
            .await?;
        if now != read {
            return Err(conflict("staff.time_sheet_closings"));
        }
        if self
            .open_months(closing.employee_id())
            .contains(&closing.month())
        {
            return Err(conflict("time_sheet_closings_month_key"));
        }
        self.add_closing(closing.clone());
        self.record(action);
        Ok(())
    }

    async fn save(
        &self,
        closing: &TimeSheetClosing,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut closings = self.closings.lock().unwrap();
        let Some(index) = closings.iter().position(|stored| {
            stored.id() == closing.id()
                && stored.company_id() == closing.company_id()
                && !stored.is_reopened()
        }) else {
            return Err(conflict("staff.time_sheet_closings"));
        };
        closings[index] = closing.clone();
        drop(closings);
        self.record(action);
        Ok(())
    }
}
