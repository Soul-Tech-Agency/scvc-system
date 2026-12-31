use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Documents, SheetSources, TimeSheetView, time_sheet, told_of_absences};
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
        let documents = Documents::for_actor(actor, &employee);
        let view = time_sheet(&self.sources, employee, month, documents, now).await?;
        Ok(GetTimeSheetResponse {
            data: if told_of_absences(actor) {
                view
            } else {
                view.hours_only()
            },
            server_time: now,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        FULL_WEEK, World, at, date, integration, invalid_field, member, owner,
    };
    use crate::application::usecases::time_punch::add::{AddPunchRequest, AddPunchUseCase};
    use crate::application::usecases::time_punch::disregard::{
        DisregardPunchRequest, DisregardPunchUseCase,
    };
    use crate::application::usecases::time_sheet::close::{
        CloseTimeSheetRequest, CloseTimeSheetUseCase,
    };
    use crate::application::usecases::time_sheet::reopen::{
        ReopenTimeSheetRequest, ReopenTimeSheetUseCase,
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
                &member(world.company_id, &["time_punch:read", "employee:read"]),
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
            Some("Cerealista Magno")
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
    async fn the_documents_go_only_to_owners_members_with_employee_read_and_himself() {
        let world = World::new();
        let read = |actor: shared_kernel::Actor| {
            let usecase = usecase(&world);
            let request = request(&world, "2025-10");
            async move { usecase.handle(&actor, request).await.unwrap().data.header }
        };

        let hours_only = read(member(world.company_id, &["time_punch:read"])).await;
        let owner_view = read(owner(world.company_id)).await;
        let himself = read(crate::application::usecases::fixtures::user(
            world.company_id,
            world.jose_user,
            &["time_punch:read"],
        ))
        .await;

        assert_eq!(hours_only.employee_name.as_deref(), Some("José da Silva"));
        assert_eq!(hours_only.company_name.as_deref(), Some("Cerealista Magno"));
        assert_eq!(hours_only.employee_document, None);
        assert_eq!(hours_only.company_document, None);
        for header in [owner_view, himself] {
            assert_eq!(header.employee_document.as_deref(), Some("52998224725"));
            assert_eq!(header.company_document.as_deref(), Some("12345678000195"));
        }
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
                retry: None,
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

    #[tokio::test]
    async fn the_first_punch_of_a_month_closing_a_pair_of_the_last_one_is_not_an_entrada() {
        let world = World::new();
        world.punch(&world.jose, at(date("2025-10-31"), "22:00"));
        world.punch(&world.jose, at(date("2025-11-01"), "06:00"));
        world.punch(&world.jose, at(date("2025-11-01"), "13:00"));
        world.punch(&world.jose, at(date("2025-11-01"), "17:00"));

        let october = usecase(&world)
            .handle(&owner(world.company_id), request(&world, "2025-10"))
            .await
            .unwrap()
            .data;
        let november = usecase(&world)
            .handle(&owner(world.company_id), request(&world, "2025-11"))
            .await
            .unwrap()
            .data;

        assert_eq!(line(&october, "2025-10-31").minutes(), 8 * 60);
        assert_eq!(october.sheet.days_worked(), 1);
        assert_eq!(line(&november, "2025-11-01").pairs().len(), 1);
        assert_eq!(line(&november, "2025-11-01").minutes(), 4 * 60);
        assert_eq!(november.sheet.days_worked(), 1);
    }

    #[tokio::test]
    async fn brasilias_midnight_not_utcs_decides_the_day_and_the_month_of_a_pair() {
        let world = World::new();
        world.punch(&world.jose, at(date("2025-10-31"), "23:30"));
        world.punch(&world.jose, at(date("2025-11-01"), "00:30"));
        world.punch(&world.jose, at(date("2025-11-01"), "00:31"));
        world.punch(&world.jose, at(date("2025-11-01"), "01:31"));

        let october = usecase(&world)
            .handle(&owner(world.company_id), request(&world, "2025-10"))
            .await
            .unwrap()
            .data;
        let november = usecase(&world)
            .handle(&owner(world.company_id), request(&world, "2025-11"))
            .await
            .unwrap()
            .data;

        assert_eq!(line(&october, "2025-10-31").minutes(), 60);
        assert_eq!(october.sheet.total_minutes(), 60);
        assert_eq!(line(&november, "2025-11-01").minutes(), 60);
        assert_eq!(november.sheet.total_minutes(), 60);
    }

    #[tokio::test]
    async fn the_sheet_shows_the_closing_with_who_closed_it_until_it_is_reopened() {
        let world = World::new();
        world.punches(&world.jose, date("2025-10-16"), &["07:58", "17:32"]);
        CloseTimeSheetUseCase::new(world.store.clone(), world.sources())
            .handle(
                &world.manager(&["time_punch:update"]),
                CloseTimeSheetRequest {
                    employee_id: world.jose.id(),
                    month: "2025-10".to_string(),
                    signed_on: Some(date("2025-11-03")),
                    confirm_long_days: false,
                    confirm_roles_to_check: false,
                    long_nights: Vec::new(),
                },
            )
            .await
            .unwrap();

        let closed = usecase(&world)
            .handle(&owner(world.company_id), request(&world, "2025-10"))
            .await
            .unwrap()
            .data;
        ReopenTimeSheetUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
        .handle(
            &owner(world.company_id),
            ReopenTimeSheetRequest {
                employee_id: world.jose.id(),
                month: "2025-10".to_string(),
                reason: Some("Faltou conferir".to_string()),
            },
        )
        .await
        .unwrap();
        let reopened = usecase(&world)
            .handle(&owner(world.company_id), request(&world, "2025-10"))
            .await
            .unwrap()
            .data;

        let closing = closed.closing.unwrap();
        assert_eq!(closing.signed_on(), date("2025-11-03"));
        assert_eq!(
            closed.names.get(&closing.closed_by()).map(String::as_str),
            Some("Ana Gestora")
        );
        assert!(reopened.closing.is_none());
    }

    #[tokio::test]
    async fn a_terminated_employees_sheet_and_a_month_without_punches_are_still_answered() {
        let world = World::new();
        world.punches(&world.jose, date("2025-10-16"), &["07:58", "17:32"]);
        world.store.update_employee(world.jose.id(), |jose| {
            jose.terminate(Some(date("2025-10-31")), None).unwrap()
        });

        let terminated = usecase(&world)
            .handle(&owner(world.company_id), request(&world, "2025-10"))
            .await
            .unwrap()
            .data;
        let empty = usecase(&world)
            .handle(&owner(world.company_id), request(&world, "2028-02"))
            .await
            .unwrap()
            .data;

        assert_eq!(terminated.sheet.total_minutes(), 9 * 60 + 34);
        assert_eq!(empty.sheet.days().len(), 29);
        assert_eq!(empty.sheet.total_minutes(), 0);
        assert_eq!(empty.sheet.days_worked(), 0);
    }

    #[tokio::test]
    async fn a_key_with_the_read_permission_reads_the_sheet_and_the_update_permission_alone_does_not()
     {
        let world = World::new();

        let key = usecase(&world)
            .handle(
                &integration(world.company_id, &["time_punch:read"]),
                request(&world, "2025-10"),
            )
            .await;
        let writer = usecase(&world)
            .handle(
                &member(world.company_id, &["time_punch:update"]),
                request(&world, "2025-10"),
            )
            .await;

        assert!(key.is_ok());
        assert!(matches!(
            writer,
            Err(UseCaseError::Forbidden("time_punch:read"))
        ));
    }

    #[tokio::test]
    async fn a_key_reads_the_hours_and_is_told_of_no_absence() {
        let world = World::new();
        world.schedule(&world.jose, "2025-10-01", FULL_WEEK);
        world.absence(&world.jose, "justified_absence", "2025-10-14", "2025-10-14");
        let read = async |actor: Actor| {
            usecase(&world)
                .handle(&actor, request(&world, "2025-10"))
                .await
                .unwrap()
                .data
        };

        let person = read(member(world.company_id, &["time_punch:read"])).await;
        let key = read(integration(world.company_id, &["time_punch:read"])).await;

        assert_eq!(person.absences.len(), 1);
        assert!(line(&person, "2025-10-14").situation().is_some());
        assert!(key.absences.is_empty());
        assert_eq!(key.sheet, person.sheet.hours_only());
    }

    #[tokio::test]
    async fn a_month_closed_again_after_a_reopening_counts_the_punches_recorded_meanwhile() {
        let world = World::new();
        let (_, held) = world.held_punch();
        ReopenTimeSheetUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
        .handle(
            &owner(world.company_id),
            ReopenTimeSheetRequest {
                employee_id: world.jose.id(),
                month: "2025-10".to_string(),
                reason: Some("Conferir a saída".to_string()),
            },
        )
        .await
        .unwrap();
        let reopened = usecase(&world)
            .handle(&owner(world.company_id), request(&world, "2025-10"))
            .await
            .unwrap()
            .data;
        world.close_month_at(&world.jose, "2025-10", at(date("2025-11-03"), "10:00"));

        let closed_again = usecase(&world)
            .handle(&owner(world.company_id), request(&world, "2025-10"))
            .await
            .unwrap()
            .data;

        for view in [reopened, closed_again] {
            let night = &line(&view, "2025-10-31").pairs()[0];
            assert_eq!(night.saida().map(|saida| saida.punch_id), Some(held.id()));
            assert_eq!(night.minutes(), 8 * 60);
        }
    }

    #[tokio::test]
    async fn the_closed_months_open_entrada_stays_incomplete_and_the_new_month_starts_clean() {
        let world = World::new();
        let (entrada, held) = world.held_punch();

        let october = usecase(&world)
            .handle(&owner(world.company_id), request(&world, "2025-10"))
            .await
            .unwrap()
            .data;
        let november = usecase(&world)
            .handle(&owner(world.company_id), request(&world, "2025-11"))
            .await
            .unwrap()
            .data;

        let night = &line(&october, "2025-10-31").pairs()[0];
        assert_eq!(night.entrada().punch_id, entrada.id());
        assert_eq!(night.saida(), None);
        assert!(night.incomplete());
        assert!(!night.in_progress());
        assert_eq!(october.sheet.days_worked(), 1);
        assert_eq!(
            line(&november, "2025-11-01").pairs()[0].entrada().punch_id,
            held.id()
        );
        assert_eq!(november.sheet.total_minutes(), 0);
        assert_eq!(november.sheet.days_worked(), 1);
        assert!(october.closing.is_some());
    }
}
