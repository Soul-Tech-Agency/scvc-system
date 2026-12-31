use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use super::store::FakeStore;
use crate::application::repositories::traits::absence_repository::AbsenceRepository;
use crate::application::repositories::traits::work_schedule_repository::ExpectedHoursRead;
use crate::enterprise::entities::absence::Absence;

#[async_trait]
impl AbsenceRepository for FakeStore {
    async fn of_employees(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
    ) -> Result<Vec<Absence>, RepositoryError> {
        let mut found = self.absences();
        found.retain(|absence| {
            absence.company_id() == company_id && employee_ids.contains(&absence.employee_id())
        });
        found.sort_by_key(|absence| (absence.employee_id(), absence.starts_on()));
        Ok(found)
    }

    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Absence>, RepositoryError> {
        Ok(self
            .absences()
            .into_iter()
            .find(|absence| absence.company_id() == company_id && absence.id() == id))
    }

    async fn register(
        &self,
        absence: &Absence,
        _created_by: Uuid,
        read: &ExpectedHoursRead,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.check(absence.company_id(), absence.employee_id(), read)
            .await?;
        self.add_absence(*absence);
        self.record(action);
        Ok(())
    }

    async fn remove(
        &self,
        absence: &Absence,
        _removed_by: Uuid,
        read: &ExpectedHoursRead,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.check(absence.company_id(), absence.employee_id(), read)
            .await?;
        self.absences
            .lock()
            .unwrap()
            .retain(|stored| stored.id() != absence.id());
        self.record(action);
        Ok(())
    }
}
