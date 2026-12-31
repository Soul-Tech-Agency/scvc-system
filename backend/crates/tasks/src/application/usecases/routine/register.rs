use std::collections::HashSet;
use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, key_reused, once, record_removed};
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{SentRecurrence, labels_of, routine_state};
use crate::application::repositories::traits::unit_of_work::{
    Changes, ROUTINE_LIMIT_CONFLICT, Stored, UnitOfWork,
};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::require_active_area;
use crate::application::usecases::responsibles::{self, Choice};
use crate::application::usecases::routine_run::missing_runs;
use crate::application::usecases::task::require_sector_of_area;
use crate::enterprise::entities::routine::{ItemInput, NewRoutine, Routine, routine_limit};
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::people::RESPONSIBLES;
use crate::enterprise::value_objects::person_ref::PersonRef;

pub struct RegisterRoutineRequest {
    pub title: String,
    pub area_id: Uuid,
    pub sector_id: Option<Uuid>,
    pub responsibles: Vec<PersonRef>,
    pub recurrence: SentRecurrence,
    pub start_date: Option<NaiveDate>,
    pub items: Vec<ItemInput>,
    pub retry: Option<RequestKey>,
}

pub struct RegisterRoutineResponse {
    pub data: Routine,
    pub labels: Labels,
    /// The routine an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterRoutineUseCase {
    lookups: Lookups,
    unit_of_work: Arc<dyn UnitOfWork>,
}

fn not_saved(error: RepositoryError) -> UseCaseError {
    match error {
        RepositoryError::Conflict(what) if what == ROUTINE_LIMIT_CONFLICT => routine_limit().into(),
        error => error.into(),
    }
}

impl RegisterRoutineUseCase {
    pub fn new(lookups: Lookups, unit_of_work: Arc<dyn UnitOfWork>) -> Self {
        Self {
            lookups,
            unit_of_work,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        mut request: RegisterRoutineRequest,
    ) -> Result<RegisterRoutineResponse, UseCaseError> {
        actor.require("routine:create")?;
        let attempt = request
            .retry
            .take()
            .map(|retry| Attempt::new(actor, retry))
            .transpose()?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.unit_of_work.saved_by(attempt),
            self.save(actor, request, attempt.as_ref()),
        )
        .await?;
        let (id, replayed) = match outcome {
            Outcome::Saved(id) => (id, false),
            Outcome::Replayed(id) => (id, true),
        };

        let routine = self
            .lookups
            .routines
            .find(actor.company_id(), id)
            .await?
            .filter(|routine| !routine.is_removed())
            .ok_or_else(record_removed)?;
        if replayed && routine.version() > 0 && !actor.has("routine:read") {
            return Err(key_reused());
        }
        let labels = labels_of(&self.lookups, actor, std::slice::from_ref(&routine)).await?;
        Ok(RegisterRoutineResponse {
            data: routine,
            labels,
            replayed,
        })
    }

    async fn save(
        &self,
        actor: &Actor,
        request: RegisterRoutineRequest,
        attempt: Option<&Attempt>,
    ) -> Result<Uuid, UseCaseError> {
        let company_id = actor.company_id();
        let today = today();
        let choice = Choice {
            rules: &RESPONSIBLES,
            people: request.responsibles,
        };
        let people = responsibles::chosen(&self.lookups, company_id, &choice, today).await?;
        let routine = Routine::new(
            NewRoutine {
                company_id,
                title: &request.title,
                area_id: request.area_id,
                sector_id: request.sector_id,
                responsibles: &people,
                recurrence: request.recurrence.checked()?,
                start_date: request.start_date,
                items: &request.items,
            },
            today,
        )?;
        require_active_area(&*self.lookups.areas, company_id, routine.area_id()).await?;
        require_sector_of_area(
            &*self.lookups.sectors,
            company_id,
            Some(routine.area_id()),
            routine.sector_id(),
        )
        .await?;
        responsibles::require_current(
            &self.lookups,
            company_id,
            routine.responsibles(),
            RESPONSIBLES.field,
            today,
        )
        .await?;

        let id = routine.id();
        let action = ActionPerformed::new(actor, "tasks.routine.register", "routine", id)
            .after(routine_state(&routine));
        self.unit_of_work
            .commit(Changes {
                new_runs: missing_runs(&routine, &HashSet::new(), today),
                routines: vec![Stored::New(routine)],
                actions: vec![action],
                attempt: attempt.map(|attempt| (attempt.clone(), id)),
                ..Changes::default()
            })
            .await
            .map_err(not_saved)?;
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{World, days_from_today, integration};
    use crate::enterprise::entities::area::Area;
    use crate::enterprise::entities::routine::MAX_ACTIVE_ROUTINES;
    use crate::enterprise::value_objects::recurrence::RecurrenceKind;

    fn usecase(world: &World) -> RegisterRoutineUseCase {
        RegisterRoutineUseCase::new(world.lookups(), world.store.clone())
    }

    fn request(area: &Area, responsibles: Vec<PersonRef>) -> RegisterRoutineRequest {
        RegisterRoutineRequest {
            title: "Tratar as galinhas".to_string(),
            area_id: area.id(),
            sector_id: None,
            responsibles,
            recurrence: SentRecurrence {
                kind: RecurrenceKind::Daily,
                every_days: None,
                weekdays: Vec::new(),
            },
            start_date: None,
            items: ["Ração", "Água", "Ovos"]
                .into_iter()
                .map(|text| ItemInput {
                    id: None,
                    text: text.to_string(),
                })
                .collect(),
            retry: None,
        }
    }

    fn refusal(result: Result<RegisterRoutineResponse, UseCaseError>) -> (&'static str, String) {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => (field, message),
            Err(other) => panic!("expected invalid, got {other:?}"),
            Ok(_) => panic!("expected invalid, got a routine"),
        }
    }

    #[tokio::test]
    async fn a_routine_due_today_has_todays_run_at_once_with_its_items() {
        let world = World::new();
        let area = world.area("Animais");

        let response = usecase(&world)
            .handle(
                &world.member(world.ana, &["routine:create"]),
                request(&area, vec![PersonRef::Member(world.joao)]),
            )
            .await
            .unwrap();

        assert!(!response.replayed);
        assert_eq!(response.data.start_date(), today());
        let runs = world.store.runs();
        assert_eq!(runs.len(), 1);
        assert_eq!(
            (runs[0].routine_id, runs[0].day),
            (response.data.id(), today())
        );
        assert_eq!(runs[0].title, "Tratar as galinhas");
        assert_eq!(runs[0].responsibles, [PersonRef::Member(world.joao)]);
        let items: Vec<(&str, bool)> = runs[0]
            .items
            .iter()
            .map(|item| (item.text.as_str(), item.checked))
            .collect();
        assert_eq!(items, [("Ração", false), ("Água", false), ("Ovos", false)]);
        let action = &world.store.actions()[0];
        assert_eq!(
            (action.action.as_str(), action.entity.as_str()),
            ("tasks.routine.register", "routine")
        );
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["items"], json!(["Ração", "Água", "Ovos"]));
        assert_eq!(after["recurrence"]["kind"], "daily");
        assert!(action.personal_fields.is_empty());
    }

    #[tokio::test]
    async fn a_company_has_up_to_200_active_routines() {
        let world = World::new();
        let area = world.area("Animais");
        let joao = vec![PersonRef::Member(world.joao)];
        world.removed_routine(&area, &joao);
        for _ in 1..MAX_ACTIVE_ROUTINES {
            world.routine(&area, &joao, &[]);
        }
        let usecase = usecase(&world);

        let last = usecase
            .handle(&world.owner(), request(&area, joao.clone()))
            .await;
        let one_more = usecase.handle(&world.owner(), request(&area, joao)).await;

        assert!(last.is_ok());
        match one_more {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "routine_limit");
                assert_eq!(
                    message,
                    "Esta companhia já tem 200 rotinas ativas. Remova uma que não usa mais para cadastrar outra."
                );
            }
            Err(other) => panic!("expected routine_limit, got {other:?}"),
            Ok(_) => panic!("expected routine_limit, got a routine"),
        }
        assert_eq!(world.store.routines().len(), 201);
        assert_eq!(world.store.runs().len(), 1);
    }

    #[tokio::test]
    async fn a_routine_that_starts_tomorrow_has_no_run_today() {
        let world = World::new();
        let area = world.area("Animais");

        usecase(&world)
            .handle(
                &world.owner(),
                RegisterRoutineRequest {
                    start_date: Some(days_from_today(1)),
                    ..request(&area, vec![PersonRef::Member(world.joao)])
                },
            )
            .await
            .unwrap();

        assert!(world.store.runs().is_empty());
    }

    #[tokio::test]
    async fn an_employee_without_login_is_accepted_and_one_who_left_or_of_another_company_is_not() {
        let world = World::new();
        let area = world.area("Animais");
        let (luiz, former) = (Uuid::now_v7(), Uuid::now_v7());
        for (partner_id, name) in [(luiz, "Luiz"), (former, "José")] {
            world.employees.hire(
                world.company_id,
                partner_id,
                name,
                days_from_today(-90),
                None,
            );
        }
        world
            .employees
            .terminate(world.company_id, former, days_from_today(-1));
        let elsewhere = Uuid::now_v7();
        world.employees.hire(
            Uuid::now_v7(),
            elsewhere,
            "Maria",
            days_from_today(-90),
            None,
        );

        let saved = usecase(&world)
            .handle(
                &world.owner(),
                request(&area, vec![PersonRef::Employee(luiz)]),
            )
            .await
            .unwrap();

        assert_eq!(saved.data.responsibles(), [PersonRef::Employee(luiz)]);
        for partner_id in [former, elsewhere] {
            let refused = usecase(&world)
                .handle(
                    &world.owner(),
                    request(&area, vec![PersonRef::Employee(partner_id)]),
                )
                .await;
            assert_eq!(
                refusal(refused),
                (
                    "responsibles",
                    "Escolha um membro ou um funcionário atual da companhia.".to_string()
                )
            );
        }
        assert_eq!(world.store.routines().len(), 1);
    }

    #[tokio::test]
    async fn a_member_who_is_an_employee_is_stored_as_the_employee_and_once() {
        let world = World::new();
        let area = world.area("Animais");
        let partner_id = Uuid::now_v7();
        world.employees.hire(
            world.company_id,
            partner_id,
            "João",
            days_from_today(-90),
            Some(world.joao),
        );

        let response = usecase(&world)
            .handle(
                &world.owner(),
                request(
                    &area,
                    vec![
                        PersonRef::Member(world.joao),
                        PersonRef::Employee(partner_id),
                    ],
                ),
            )
            .await
            .unwrap();

        assert_eq!(
            response.data.responsibles(),
            [PersonRef::Employee(partner_id)]
        );
    }

    #[tokio::test]
    async fn the_area_is_active_and_the_sector_is_active_in_it() {
        let world = World::new();
        let (animais, patio) = (world.area("Animais"), world.area("Pátio"));
        let galinheiro = world.sector(&animais, "Galinheiro", 1, &[]);
        let joao = vec![PersonRef::Member(world.joao)];
        let other_area = World::new().area("Outra");

        let place = |area: &Area, sector_id: Option<Uuid>| RegisterRoutineRequest {
            sector_id,
            ..request(area, joao.clone())
        };
        let ok = usecase(&world)
            .handle(&world.owner(), place(&animais, Some(galinheiro.id())))
            .await;
        let other_company = usecase(&world)
            .handle(&world.owner(), place(&other_area, None))
            .await;
        let other_sector = usecase(&world)
            .handle(&world.owner(), place(&patio, Some(galinheiro.id())))
            .await;

        assert!(ok.is_ok());
        assert_eq!(
            refusal(other_company),
            ("area_id", "Escolha uma área ativa.".to_string())
        );
        assert_eq!(
            refusal(other_sector),
            (
                "sector_id",
                "Escolha um setor ativo desta área.".to_string()
            )
        );
    }

    #[tokio::test]
    async fn needs_the_permission_before_anything_else() {
        let world = World::new();
        let area = world.area("Animais");
        let invalid = RegisterRoutineRequest {
            title: String::new(),
            ..request(&area, Vec::new())
        };

        let refused = usecase(&world)
            .handle(
                &world.member(world.joao, &["routine:read", "routine:update"]),
                invalid,
            )
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Forbidden("routine:create"))
        ));
        assert!(world.store.routines().is_empty());
    }

    #[tokio::test]
    async fn an_integration_key_registers_too() {
        let world = World::new();
        let area = world.area("Animais");

        let response = usecase(&world)
            .handle(
                &integration(world.company_id, &["routine:create"]),
                request(&area, vec![PersonRef::Member(world.joao)]),
            )
            .await;

        assert!(response.is_ok());
    }
}
