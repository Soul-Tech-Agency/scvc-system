use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use super::store::{FakeStore, conflict};
use crate::application::repositories::traits::work_schedule_repository::{
    SchedulesRead, WorkScheduleRepository,
};
use crate::enterprise::entities::work_schedule::WorkSchedule;

impl FakeStore {
    async fn check(
        &self,
        schedule: &WorkSchedule,
        read: &SchedulesRead,
    ) -> Result<(), RepositoryError> {
        let (company_id, employee_id) = (schedule.company_id(), schedule.employee_id());
        if !self.employee_is_live(company_id, employee_id) {
            return Err(conflict("staff.employees"));
        }
        let mut closed_months = read.closed_months.clone();
        closed_months.sort();
        if closed_months != self.open_months(employee_id) {
            return Err(conflict("staff.time_sheet_closings"));
        }
        if self.of_employees(company_id, &[employee_id]).await? != read.schedules {
            return Err(conflict("staff.work_schedules"));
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
        read: &SchedulesRead,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.check(schedule, read).await?;
        self.take_schedule(schedule);
        self.add_schedule(schedule.clone());
        self.record(action);
        Ok(())
    }

    async fn remove(
        &self,
        schedule: &WorkSchedule,
        _removed_by: Uuid,
        read: &SchedulesRead,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.check(schedule, read).await?;
        self.take_schedule(schedule);
        self.record(action);
        Ok(())
    }
}
