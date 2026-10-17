use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::{Actor, UseCaseError};

use super::{SheetSources, TimeSheetView, time_sheet};
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::usecases::own_employee;
use crate::enterprise::entities::time_punch::not_an_employee;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::month::Month;

pub struct GetOwnTimeSheetRequest {
    pub month: String,
}

pub struct GetOwnTimeSheetResponse {
    pub data: TimeSheetView,
    pub server_time: DateTime<Utc>,
}

pub struct GetOwnTimeSheetUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    sources: SheetSources,
}

impl GetOwnTimeSheetUseCase {
    pub fn new(employee_repository: Arc<dyn EmployeeRepository>, sources: SheetSources) -> Self {
        Self {
            employee_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetOwnTimeSheetRequest,
    ) -> Result<GetOwnTimeSheetResponse, UseCaseError> {
        let now = Utc::now();
        let employee = own_employee(actor, self.employee_repository.as_ref(), date_of(now))
            .await?
            .ok_or_else(not_an_employee)?;
        let month = Month::parse(&request.month)?;
        let data = time_sheet(&self.sources, employee, month, now).await?;
        Ok(GetOwnTimeSheetResponse {
            data,
            server_time: now,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, date, integration, member, rule_code};

    fn usecase(world: &World) -> GetOwnTimeSheetUseCase {
        GetOwnTimeSheetUseCase::new(world.store.clone(), world.sources())
    }

    #[tokio::test]
    async fn the_employee_reads_his_own_sheet_without_any_permission() {
        let world = World::new();
        world.punches(
            &world.jose,
            date("2025-10-16"),
            &["07:58", "11:30", "13:00", "17:32"],
        );
        world.punches(&world.antonio, date("2025-10-16"), &["07:00", "16:00"]);

        let view = usecase(&world)
            .handle(
                &world.jose_actor(),
                GetOwnTimeSheetRequest {
                    month: "2025-10".to_string(),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(view.employee.id(), world.jose.id());
        assert_eq!(view.sheet.total_minutes(), 8 * 60 + 4);
    }

    #[tokio::test]
    async fn someone_who_is_not_a_current_employee_is_refused() {
        let world = World::new();

        for actor in [
            member(world.company_id, &["time_punch:read"]),
            integration(world.company_id, &["time_punch:read"]),
        ] {
            assert_eq!(
                rule_code(
                    usecase(&world)
                        .handle(
                            &actor,
                            GetOwnTimeSheetRequest {
                                month: "2025-10".to_string()
                            }
                        )
                        .await
                ),
                "not_an_employee"
            );
        }
    }
}
