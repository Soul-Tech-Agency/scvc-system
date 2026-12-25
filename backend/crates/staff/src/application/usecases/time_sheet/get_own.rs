use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Documents, SheetSources, TimeSheetView, time_sheet};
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
    pub last_punch_id: Option<Uuid>,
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
        let last_punch_id = self
            .sources
            .punches
            .last_valid(actor.company_id(), employee.id())
            .await?;
        let data = time_sheet(&self.sources, employee, month, Documents::Shown, now).await?;
        Ok(GetOwnTimeSheetResponse {
            data,
            server_time: now,
            last_punch_id,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        World, date, integration, invalid_field, member, rule_code,
    };
    use crate::enterprise::entities::time_punch_adjustment::{Adjustment, TimePunchAdjustment};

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
        assert_eq!(
            view.header.employee_document.as_deref(),
            Some("52998224725")
        );
        assert_eq!(
            view.header.company_document.as_deref(),
            Some("12345678000195")
        );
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

    #[tokio::test]
    async fn a_diarista_with_an_account_sees_the_days_he_worked_and_nothing_missing() {
        let world = World::new();
        world.punches(&world.antonio, date("2025-10-05"), &["07:00", "16:00"]);
        world.punches(&world.antonio, date("2025-10-09"), &["07:00", "15:30"]);

        let view = usecase(&world)
            .handle(
                &world.antonio_actor(),
                GetOwnTimeSheetRequest {
                    month: "2025-10".to_string(),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(view.employee.id(), world.antonio.id());
        assert_eq!(view.sheet.days_worked(), 2);
        assert_eq!(view.sheet.total_minutes(), 17 * 60 + 30);
        assert!(view.sheet.days().iter().all(|day| !day.incomplete()));
    }

    #[tokio::test]
    async fn he_sees_which_punches_were_adjusted() {
        let world = World::new();
        let punches = world.punches(&world.jose, date("2025-10-16"), &["07:58", "17:32"]);
        world.store.add_adjustment(
            TimePunchAdjustment::new(
                &punches[1],
                Adjustment::Add,
                Some("Esqueceu de bater a saída"),
                world.manager_user,
            )
            .unwrap(),
        );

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

        assert!(view.adjusted.contains(&punches[1].id()));
        assert!(!view.adjusted.contains(&punches[0].id()));
    }

    #[tokio::test]
    async fn a_bad_month_is_invalid_and_a_terminated_employee_is_refused() {
        let world = World::new();
        let bad = usecase(&world)
            .handle(
                &world.jose_actor(),
                GetOwnTimeSheetRequest {
                    month: "10-2025".to_string(),
                },
            )
            .await;
        world.store.update_employee(world.jose.id(), |jose| {
            jose.terminate(Some(date("2025-01-31")), None).unwrap()
        });
        let terminated = usecase(&world)
            .handle(
                &world.jose_actor(),
                GetOwnTimeSheetRequest {
                    month: "2025-01".to_string(),
                },
            )
            .await;

        assert_eq!(invalid_field(bad), "month");
        assert_eq!(rule_code(terminated), "not_an_employee");
    }
}
