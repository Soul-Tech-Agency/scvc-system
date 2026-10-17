use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{SheetSources, TimeSheetView, time_sheet};
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::usecases::require_or_hide;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::month::Month;

pub struct GetTimeSheetRequest {
    pub employee_id: Uuid,
    pub month: String,
}

pub struct GetTimeSheetResponse {
    pub data: TimeSheetView,
    pub server_time: DateTime<Utc>,
}

pub struct GetTimeSheetUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    sources: SheetSources,
}

impl GetTimeSheetUseCase {
    pub fn new(employee_repository: Arc<dyn EmployeeRepository>, sources: SheetSources) -> Self {
        Self {
            employee_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetTimeSheetRequest,
    ) -> Result<GetTimeSheetResponse, UseCaseError> {
        let now = Utc::now();
        require_or_hide(
            actor,
            "time_punch:read",
            self.employee_repository.as_ref(),
            date_of(now),
        )
        .await?;

        let month = Month::parse(&request.month)?;
        let employee = self
            .employee_repository
            .find_by_id(actor.company_id(), request.employee_id)
            .await?
            .ok_or(UseCaseError::NotFound("employee"))?;
        let data = time_sheet(&self.sources, employee, month, now).await?;
        Ok(GetTimeSheetResponse {
            data,
            server_time: now,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, at, date, invalid_field, member, owner};
    use crate::application::usecases::time_punch::add::{AddPunchRequest, AddPunchUseCase};
    use crate::application::usecases::time_punch::disregard::{
        DisregardPunchRequest, DisregardPunchUseCase,
    };

    fn usecase(world: &World) -> GetTimeSheetUseCase {
        GetTimeSheetUseCase::new(world.store.clone(), world.sources())
    }

    fn request(world: &World, month: &str) -> GetTimeSheetRequest {
        GetTimeSheetRequest {
            employee_id: world.jose.id(),
            month: month.to_string(),
        }
    }

    fn line<'a>(
        view: &'a TimeSheetView,
        day: &str,
    ) -> &'a crate::enterprise::value_objects::time_sheet::SheetDay {
        view.sheet
            .days()
            .iter()
            .find(|line| line.date() == date(day))
            .unwrap()
    }

    #[tokio::test]
    async fn the_sheet_has_the_header_every_day_its_pairs_and_the_totals() {
        let world = World::new();
        world.punches(
            &world.jose,
            date("2025-10-16"),
            &["07:58", "11:30", "13:00", "17:32"],
        );

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &["time_punch:read"]),
                request(&world, "2025-10"),
            )
            .await
            .unwrap();

        let view = response.data;
        assert_eq!(view.sheet.days().len(), 31);
        assert_eq!(line(&view, "2025-10-16").minutes(), 8 * 60 + 4);
        assert_eq!(view.sheet.total_minutes(), 8 * 60 + 4);
        assert_eq!(view.sheet.days_worked(), 1);
        assert_eq!(
            view.header.company_name.as_deref(),
            Some("Cerealista Marco")
        );
        assert_eq!(
            view.header.company_document.as_deref(),
            Some("12345678000195")
        );
        assert_eq!(view.header.employee_name.as_deref(), Some("José da Silva"));
        assert_eq!(
            view.header.employee_document.as_deref(),
            Some("52998224725")
        );
        assert_eq!(view.employee.job_title(), "Operador de secador");
        assert!(view.closing.is_none());
        assert!(response.server_time <= Utc::now());
    }

    #[tokio::test]
    async fn a_forgotten_saida_added_by_the_manager_fixes_the_long_pair() {
        let world = World::new();
        let day = date("2025-10-16");
        world.punches(&world.jose, day, &["07:58", "11:30", "13:00"]);
        world.punch(&world.jose, at(date("2025-10-17"), "07:00"));
        let before = usecase(&world)
            .handle(&owner(world.company_id), request(&world, "2025-10"))
            .await
            .unwrap()
            .data;
        let added = AddPunchUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
        .handle(
            &world.manager(&["time_punch:update"]),
            AddPunchRequest {
                employee_id: world.jose.id(),
                punched_at: Some(at(day, "17:30")),
                reason: Some("Esqueceu de bater a saída".to_string()),
            },
        )
        .await
        .unwrap()
        .data;

        let after = usecase(&world)
            .handle(&owner(world.company_id), request(&world, "2025-10"))
            .await
            .unwrap()
            .data;

        let long = &line(&before, "2025-10-16").pairs()[1];
        assert_eq!(long.minutes(), 18 * 60);
        assert!(long.long());
        assert_eq!(line(&after, "2025-10-16").minutes(), 8 * 60 + 2);
        assert!(after.adjusted.contains(&added.id()));
        let next = line(&after, "2025-10-17");
        assert_eq!(next.pairs().len(), 1);
        assert!(next.pairs()[0].incomplete());
    }

    #[tokio::test]
    async fn an_incomplete_day_shows_its_closed_pairs_only() {
        let world = World::new();
        world.punches(
            &world.jose,
            date("2025-10-16"),
            &["07:58", "11:30", "13:00"],
        );

        let view = usecase(&world)
            .handle(&owner(world.company_id), request(&world, "2025-10"))
            .await
            .unwrap()
            .data;

        assert!(line(&view, "2025-10-16").incomplete());
        assert_eq!(line(&view, "2025-10-16").minutes(), 3 * 60 + 32);
    }

    #[tokio::test]
    async fn a_disregarded_punch_stays_on_the_sheet_apart() {
        let world = World::new();
        let punches = world.punches(
            &world.jose,
            date("2025-10-16"),
            &["07:58", "07:59", "11:30"],
        );
        DisregardPunchUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
        .handle(
            &owner(world.company_id),
            DisregardPunchRequest {
                id: punches[1].id(),
                reason: Some("Duplicada".to_string()),
            },
        )
        .await
        .unwrap();

        let view = usecase(&world)
            .handle(&owner(world.company_id), request(&world, "2025-10"))
            .await
            .unwrap()
            .data;

        let day = line(&view, "2025-10-16");
        assert_eq!(day.disregarded()[0].punch_id, punches[1].id());
        assert_eq!(day.minutes(), 3 * 60 + 32);
        assert!(!view.adjusted.contains(&punches[1].id()));
    }

    #[tokio::test]
    async fn a_diaristas_sheet_counts_the_days_he_worked() {
        let world = World::new();
        world.punches(&world.antonio, date("2025-10-05"), &["07:00", "16:00"]);
        world.punches(&world.antonio, date("2025-10-09"), &["07:00", "15:30"]);

        let view = usecase(&world)
            .handle(
                &owner(world.company_id),
                GetTimeSheetRequest {
                    employee_id: world.antonio.id(),
                    month: "2025-10".to_string(),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(view.sheet.days_worked(), 2);
        assert_eq!(view.sheet.total_minutes(), 17 * 60 + 30);
        assert!(view.sheet.days().iter().all(|day| !day.incomplete()));
    }

    #[tokio::test]
    async fn an_invalid_month_is_invalid() {
        let world = World::new();

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(&owner(world.company_id), request(&world, "2025-13"))
                    .await
            ),
            "month"
        );
    }

    #[tokio::test]
    async fn an_employee_asking_for_anothers_sheet_is_told_not_found() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(&world.antonio_actor(), request(&world, "2025-10"))
                .await,
            Err(UseCaseError::NotFound("employee"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["employee:read"]),
                    request(&world, "2025-10")
                )
                .await,
            Err(UseCaseError::Forbidden("time_punch:read"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), request(&world, "2025-10"))
                .await,
            Err(UseCaseError::NotFound("employee"))
        ));
    }
}
