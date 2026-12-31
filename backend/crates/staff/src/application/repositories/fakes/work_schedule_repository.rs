use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use super::store::{FakeStore, conflict};
use crate::application::repositories::traits::absence_repository::AbsenceRepository;
use crate::application::repositories::traits::work_schedule_repository::{
    ExpectedHoursRead, WorkScheduleRepository,
};
use crate::enterprise::entities::work_schedule::WorkSchedule;

impl FakeStore {
    pub(super) async fn check(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        read: &ExpectedHoursRead,
    ) -> Result<(), RepositoryError> {
        if !self.employee_is_live(company_id, employee_id) {
            return Err(conflict("staff.employees"));
        }
        let mut closed_months = read.closed_months.clone();
        closed_months.sort();
        if closed_months != self.open_months(employee_id) {
            return Err(conflict("staff.time_sheet_closings"));
        }
        let ids = [employee_id];
        if WorkScheduleRepository::of_employees(self, company_id, &ids).await? != read.schedules {
            return Err(conflict("staff.work_schedules"));
        }
        if AbsenceRepository::of_employees(self, company_id, &ids).await? != read.absences {
            return Err(conflict("staff.absences"));
        }
        Ok(())
    }

    fn take_schedule(&self, schedule: &WorkSchedule) {
        self.schedules.lock().unwrap().retain(|stored| {
            stored.employee_id() != schedule.employee_id()
                || stored.starts_on() != schedule.starts_on()
        });
    }
}

#[async_trait]
impl WorkScheduleRepository for FakeStore {
    async fn of_employees(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
    ) -> Result<Vec<WorkSchedule>, RepositoryError> {
        let mut found: Vec<WorkSchedule> = self
            .schedules
            .lock()
            .unwrap()
            .iter()
            .filter(|schedule| {
                schedule.company_id() == company_id
                    && employee_ids.contains(&schedule.employee_id())
            })
            .cloned()
            .collect();
        found.sort_by_key(|schedule| (schedule.employee_id(), schedule.starts_on()));
        Ok(found)
    }

    async fn save(
        &self,
        schedule: &WorkSchedule,
        _saved_by: Uuid,
        read: &ExpectedHoursRead,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.check(schedule.company_id(), schedule.employee_id(), read)
            .await?;
        self.take_schedule(schedule);
        self.add_schedule(schedule.clone());
        self.record(action);
        Ok(())
    }

    async fn remove(
        &self,
        schedule: &WorkSchedule,
        _removed_by: Uuid,
        read: &ExpectedHoursRead,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.check(schedule.company_id(), schedule.employee_id(), read)
            .await?;
        self.take_schedule(schedule);
        self.record(action);
        Ok(())
    }
}
