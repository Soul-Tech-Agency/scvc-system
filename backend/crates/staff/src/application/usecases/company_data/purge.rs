use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::company_data_repository::{
    CompanyDataCounts, CompanyDataRepository,
};
use crate::application::usecases::require_system;

pub struct PurgeCompanyDataRequest {
    pub inbox: InboxEntry,
}

pub struct PurgeCompanyDataResponse {
    pub data: Option<CompanyDataCounts>,
}

pub struct PurgeCompanyDataUseCase {
    company_data_repository: Arc<dyn CompanyDataRepository>,
}

impl PurgeCompanyDataUseCase {
    pub fn new(company_data_repository: Arc<dyn CompanyDataRepository>) -> Self {
        Self {
            company_data_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeCompanyDataRequest,
    ) -> Result<PurgeCompanyDataResponse, UseCaseError> {
        require_system(actor)?;

        let counts = self
            .company_data_repository
            .count(actor.company_id())
            .await?;
        if counts.is_empty() {
            self.company_data_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(PurgeCompanyDataResponse { data: None });
        }

        let action =
            ActionPerformed::new(actor, "staff.company_purged", "company", actor.company_id())
                .after(json!({
                    "employees": counts.employees,
                    "time_punches": counts.time_punches,
                    "time_punch_adjustments": counts.time_punch_adjustments,
                    "time_sheet_closings": counts.time_sheet_closings,
                    "employee_salaries": counts.employee_salaries,
                    "salary_launches": counts.salary_launches,
                    "write_idempotency": counts.write_idempotency,
                    "time_clock_invitations": counts.time_clock_invitations,
                    "work_schedules": counts.work_schedules,
                    "absences": counts.absences,
                }));
        let purged = self
            .company_data_repository
            .purge(actor.company_id(), &action, &request.inbox)
            .await?;

        Ok(PurgeCompanyDataResponse {
            data: purged.then_some(counts),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        FULL_WEEK, World, at, days_ago, inbox, owner, system,
    };

    #[tokio::test]
    async fn deletes_every_record_of_the_company_once_with_counts() {
        let world = World::new();
        let other = World::new();
        world.store.add_employee(other.jose.clone());
        world.punch(&world.jose, at(days_ago(1), "07:58"));
        world.punch(&other.jose, at(days_ago(1), "07:58"));
        for jose in [&world.jose, &other.jose] {
            world.schedule(jose, "2026-10-01", FULL_WEEK);
            world.absence(jose, "vacation", "2026-10-19", "2026-10-30");
        }
        let usecase = PurgeCompanyDataUseCase::new(world.store.clone());
        let entry = inbox("staff.CompanyPurged");

        let first = usecase
            .handle(
                &system(world.company_id),
                PurgeCompanyDataRequest { inbox: entry },
            )
            .await
            .unwrap();
        let again = usecase
            .handle(
                &system(world.company_id),
                PurgeCompanyDataRequest { inbox: entry },
            )
            .await
            .unwrap();

        assert_eq!(
            first.data,
            Some(CompanyDataCounts {
                employees: 3,
                time_punches: 1,
                time_punch_adjustments: 0,
                time_sheet_closings: 0,
                employee_salaries: 0,
                salary_launches: 0,
                write_idempotency: 0,
                time_clock_invitations: 0,
                work_schedules: 1,
                absences: 1,
            })
        );
        assert_eq!(again.data, None);
        assert_eq!(world.store.employees(), std::slice::from_ref(&other.jose));
        assert_eq!(world.store.punches().len(), 1);
        assert_eq!(world.store.schedules()[0].employee_id(), other.jose.id());
        assert_eq!(world.store.absences()[0].employee_id(), other.jose.id());
        assert_eq!(world.store.actions().len(), 1);
        assert_eq!(world.store.actions()[0].action, "staff.company_purged");
    }

    #[tokio::test]
    async fn only_the_system_purges() {
        let world = World::new();

        assert!(matches!(
            PurgeCompanyDataUseCase::new(world.store.clone())
                .handle(
                    &owner(world.company_id),
                    PurgeCompanyDataRequest {
                        inbox: inbox("staff.CompanyPurged")
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
