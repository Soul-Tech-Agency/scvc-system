use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    ActionRequest, Opening, PERSONAL_FIELDS, active_sector, check_action, invalid, labels_of,
    observation_state, open_task, visible_observation,
};
use crate::application::repositories::traits::observation_repository::ObservationRepository;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::responsibles;
use crate::application::usecases::routine_run::visible_run;
use crate::enterprise::entities::observation::{NewObservation, Observation};
use crate::enterprise::entities::routine_run::RoutineRun;
use crate::enterprise::entities::task::Task;
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::observation_situation::ObservationSituation;
use crate::enterprise::value_objects::record_of::RecordOf;

pub struct RegisterObservationRequest {
    pub date: Option<NaiveDate>,
    pub task_id: Option<Uuid>,
    pub routine_run_id: Option<Uuid>,
    pub sector_id: Option<Uuid>,
    pub point: Option<String>,
    pub text: String,
    pub situation: Option<ObservationSituation>,
    pub action: Option<ActionRequest>,
    pub retry: Option<RequestKey>,
}

pub struct RegisterObservationResponse {
    pub data: Observation,
    pub labels: Labels,
    /// The observation an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

/// What the observation is recorded on.
enum Record {
    Inspection,
    Task(Task),
    Run(RoutineRun),
}

impl Record {
    fn record_of(&self) -> RecordOf {
        match self {
            Record::Inspection => RecordOf::Inspection,
            Record::Task(task) => RecordOf::Task(task.id()),
            Record::Run(run) => RecordOf::RoutineRun(run.id),
        }
    }

    fn sector_id(&self) -> Option<Uuid> {
        match self {
            Record::Inspection => None,
            Record::Task(task) => task.sector_id(),
            Record::Run(run) => run.sector_id,
        }
    }

    fn task(&self) -> Option<&Task> {
        match self {
            Record::Task(task) => Some(task),
            Record::Inspection | Record::Run(_) => None,
        }
    }
}

pub struct RegisterObservationUseCase {
    lookups: Lookups,
    unit_of_work: Arc<dyn UnitOfWork>,
    observations: Arc<dyn ObservationRepository>,
}

impl RegisterObservationUseCase {
    pub fn new(
        lookups: Lookups,
        unit_of_work: Arc<dyn UnitOfWork>,
        observations: Arc<dyn ObservationRepository>,
    ) -> Self {
        Self {
            lookups,
            unit_of_work,
            observations,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        mut request: RegisterObservationRequest,
    ) -> Result<RegisterObservationResponse, UseCaseError> {
        let author_id = actor.caller().require_user()?;
        let record = self
            .record(actor, request.task_id, request.routine_run_id)
            .await?;
        let attempt = request
            .retry
            .take()
            .map(|retry| Attempt::new(actor, retry))
            .transpose()?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.unit_of_work.saved_by(attempt),
            self.save(actor, author_id, record, request, attempt.as_ref()),
        )
        .await?;
        let (observation, replayed) = match outcome {
            Outcome::Saved(observation) => (observation, false),
            Outcome::Replayed(id) => {
                let stored =
                    visible_observation(&self.lookups, &*self.observations, actor, id).await?;
                (stored, true)
            }
        };

        let labels = labels_of(&self.lookups, actor, std::slice::from_ref(&observation)).await?;
        Ok(RegisterObservationResponse {
            data: observation,
            labels,
            replayed,
        })
    }

    /// Whoever may record on it: `observation:create`, or a responsible of the task or the run.
    async fn record(
        &self,
        actor: &Actor,
        task_id: Option<Uuid>,
        routine_run_id: Option<Uuid>,
    ) -> Result<Record, UseCaseError> {
        const CREATE: &str = "observation:create";
        match (task_id, routine_run_id) {
            (None, None) => {
                actor.require(CREATE)?;
                Ok(Record::Inspection)
            }
            (Some(task_id), None) => {
                let me = responsibles::me(&self.lookups, actor, today()).await?;
                let task = self.lookups.tasks.find(actor.company_id(), task_id).await?;
                match task {
                    Some(task)
                        if actor.has(CREATE) || me.is_some_and(|me| task.is_responsible(&me)) =>
                    {
                        Ok(Record::Task(task))
                    }
                    None if actor.has(CREATE) => Err(UseCaseError::NotFound("task")),
                    _ => Err(UseCaseError::Forbidden(CREATE)),
                }
            }
            (None, Some(run_id)) => Ok(Record::Run(
                visible_run(&self.lookups, actor, run_id, CREATE).await?,
            )),
            (Some(_), Some(_)) => {
                actor.require(CREATE)?;
                Err(invalid(
                    "routine_run_id",
                    "Envie a tarefa ou a rotina, não as duas.",
                ))
            }
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        author_id: Uuid,
        record: Record,
        request: RegisterObservationRequest,
        attempt: Option<&Attempt>,
    ) -> Result<Observation, UseCaseError> {
        let company_id = actor.company_id();
        let situation = request
            .situation
            .ok_or_else(|| invalid("situation", "Escolha a situação."))?;
        let sector = match (request.sector_id, record.sector_id()) {
            (Some(sector_id), _) => {
                Some(active_sector(&self.lookups, company_id, sector_id).await?)
            }
            (None, Some(sector_id)) => self
                .lookups
                .sectors
                .find(company_id, sector_id)
                .await?
                .filter(|sector| !sector.is_removed()),
            (None, None) => None,
        };
        let observation = Observation::new(
            NewObservation {
                company_id,
                date: request.date,
                record_of: record.record_of(),
                sector_id: sector.as_ref().map(|sector| sector.id()),
                point: request.point.as_deref(),
                text: &request.text,
                situation,
                author_id,
            },
            today(),
        )?;
        check_action(situation, request.action.as_ref(), None)?;

        let mut changes = Changes {
            observations: vec![Stored::New(observation.clone())],
            actions: vec![
                ActionPerformed::new(
                    actor,
                    "tasks.observation.register",
                    "observation",
                    observation.id(),
                )
                .after(observation_state(&observation))
                .personal_fields(PERSONAL_FIELDS),
            ],
            attempt: attempt.map(|attempt| (attempt.clone(), observation.id())),
            ..Changes::default()
        };
        if let Some(action) = request.action.as_ref() {
            let opened = open_task(
                &self.lookups,
                actor,
                Opening {
                    observation: &observation,
                    action,
                    sector: sector.as_ref(),
                    record_task: record.task(),
                },
            )
            .await?;
            changes.without_login = responsibles::without_login(
                &self.lookups,
                company_id,
                opened.task.responsibles(),
                today(),
            )
            .await?;
            changes.new_tasks.push(opened);
        }
        self.unit_of_work.commit(changes).await?;
        Ok(observation)
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{World, days_from_today, integration};
    use crate::enterprise::entities::sector::Sector;
    use crate::enterprise::value_objects::person_ref::PersonRef;
    use crate::enterprise::value_objects::priority::Priority;
    use crate::enterprise::value_objects::task_origin::TaskOrigin;
    use crate::enterprise::value_objects::task_status::TaskStatus;

    fn usecase(world: &World) -> RegisterObservationUseCase {
        RegisterObservationUseCase::new(world.lookups(), world.store.clone(), world.store.clone())
    }

    fn inspection(sector: &Sector, situation: ObservationSituation) -> RegisterObservationRequest {
        RegisterObservationRequest {
            date: None,
            task_id: None,
            routine_run_id: None,
            sector_id: Some(sector.id()),
            point: Some("telhado".to_string()),
            text: "Goteira sobre os sacos de adubo".to_string(),
            situation: Some(situation),
            action: None,
            retry: None,
        }
    }

    fn action(responsibles: Option<Vec<Uuid>>) -> ActionRequest {
        ActionRequest {
            title: "Fixar a escada".to_string(),
            responsibles: None,
            responsible_ids: responsibles,
            deadline: Some(days_from_today(1)),
            priority: None,
        }
    }

    fn invalid_field(
        result: Result<RegisterObservationResponse, UseCaseError>,
    ) -> (&'static str, String) {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => (field, message),
            Err(other) => panic!("expected invalid, got {other:?}"),
            Ok(_) => panic!("expected invalid, got an observation"),
        }
    }

    #[tokio::test]
    async fn records_an_inspection_today_with_the_caller_as_author() {
        let world = World::new();
        let area = world.area("Barracão");
        let barracao = world.sector(&area, "Barracão", 1, &[]);
        let ana = world.member(world.ana, &["observation:create"]);

        let response = usecase(&world)
            .handle(&ana, inspection(&barracao, ObservationSituation::Moderate))
            .await
            .unwrap();

        let observation = response.data;
        assert_eq!(observation.date(), today());
        assert_eq!(observation.author_id(), world.ana);
        assert_eq!(observation.record_of(), RecordOf::Inspection);
        assert_eq!(observation.point(), Some("telhado"));
        assert_eq!(world.store.observation(observation.id()), Some(observation));
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "tasks.observation.register");
        assert_eq!(action.personal_fields, ["/text", "/point"]);
        assert!(world.store.tasks().is_empty());
    }

    #[tokio::test]
    async fn without_text_or_with_a_future_date_it_is_invalid() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Barracão", 1, &[]);

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &world.owner(),
                        RegisterObservationRequest {
                            text: " ".to_string(),
                            ..inspection(&sector, ObservationSituation::Ok)
                        }
                    )
                    .await
            ),
            ("text", "Descreva o que foi visto.".to_string())
        );
        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &world.owner(),
                        RegisterObservationRequest {
                            date: Some(days_from_today(1)),
                            ..inspection(&sector, ObservationSituation::Ok)
                        }
                    )
                    .await
            ),
            ("date", "A data não pode ser no futuro.".to_string())
        );
        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &world.owner(),
                        RegisterObservationRequest {
                            situation: None,
                            ..inspection(&sector, ObservationSituation::Ok)
                        }
                    )
                    .await
            ),
            ("situation", "Escolha a situação.".to_string())
        );
    }

    #[tokio::test]
    async fn a_severe_finding_opens_the_next_task_with_high_priority_and_its_place() {
        let world = World::new();
        let area = world.area("Silos e Armazenagem");
        let silo = world.sector(&area, "Silo 2", 1, &[world.pedro]);
        world.task(&area, &[world.joao]);
        let inspector = world.member(world.ana, &["observation:create"]);

        let response = usecase(&world)
            .handle(
                &inspector,
                RegisterObservationRequest {
                    text: "Escada do silo 2 solta".to_string(),
                    action: Some(action(Some(vec![world.joao]))),
                    ..inspection(&silo, ObservationSituation::Severe)
                },
            )
            .await
            .unwrap();

        let observation = response.data;
        let task = response.labels.opened_by(observation.id()).unwrap().clone();
        assert_eq!(task.number(), 2);
        assert_eq!(task.title(), "Fixar a escada");
        assert_eq!(task.priority(), Priority::High);
        assert_eq!(
            (task.area_id(), task.sector_id()),
            (Some(area.id()), Some(silo.id()))
        );
        assert_eq!(task.requester_id(), world.ana);
        assert_eq!(task.responsible_ids(), [world.joao]);
        assert_eq!(task.origin(), TaskOrigin::Observation(observation.id()));
        assert_eq!(task.status(), TaskStatus::ToDo);
        let actions: Vec<String> = world
            .store
            .actions()
            .into_iter()
            .map(|action| action.action)
            .collect();
        assert_eq!(
            actions,
            ["tasks.observation.register", "tasks.task.register"]
        );
    }

    #[tokio::test]
    async fn without_responsibles_the_task_goes_to_the_sectors_caretakers_with_the_situations_priority()
     {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[world.pedro, world.joao]);

        let response = usecase(&world)
            .handle(
                &world.owner(),
                RegisterObservationRequest {
                    action: Some(action(None)),
                    ..inspection(&sector, ObservationSituation::Minor)
                },
            )
            .await
            .unwrap();

        let task = response.labels.opened_by(response.data.id()).unwrap();
        assert_eq!(task.responsible_ids(), [world.pedro, world.joao]);
        assert_eq!(task.priority(), Priority::Low);
    }

    #[tokio::test]
    async fn a_severe_without_action_or_an_ok_with_one_is_invalid_on_action() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &world.owner(),
                        inspection(&sector, ObservationSituation::Severe)
                    )
                    .await
            ),
            (
                "action",
                "Uma observação grave precisa de uma ação.".to_string()
            )
        );
        for situation in [ObservationSituation::Ok, ObservationSituation::Done] {
            assert_eq!(
                invalid_field(
                    usecase(&world)
                        .handle(
                            &world.owner(),
                            RegisterObservationRequest {
                                action: Some(action(Some(vec![world.joao]))),
                                ..inspection(&sector, situation)
                            }
                        )
                        .await
                ),
                (
                    "action",
                    "Só uma observação leve, média ou grave abre uma tarefa.".to_string()
                )
            );
        }
        assert!(world.store.observations().is_empty());
    }

    #[tokio::test]
    async fn an_action_without_title_or_responsibles_is_invalid_on_its_fields() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &world.owner(),
                        RegisterObservationRequest {
                            action: Some(action(None)),
                            ..inspection(&sector, ObservationSituation::Moderate)
                        }
                    )
                    .await
            ),
            (
                "action.responsibles",
                "Escolha pelo menos um responsável.".to_string()
            )
        );
        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &world.owner(),
                        RegisterObservationRequest {
                            action: Some(ActionRequest {
                                title: String::new(),
                                ..action(Some(vec![world.joao]))
                            }),
                            ..inspection(&sector, ObservationSituation::Moderate)
                        }
                    )
                    .await
            ),
            ("action.title", "Informe a ação.".to_string())
        );
    }

    #[tokio::test]
    async fn an_inspection_needs_an_active_sector_of_the_company() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        let mut removed = world.sector(&area, "Antigo", 7, &[]);
        removed.remove(chrono::Utc::now());
        world
            .store
            .commit(Changes {
                sectors: vec![Stored::Changed(removed.clone())],
                ..Changes::default()
            })
            .await
            .unwrap();

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &world.owner(),
                        RegisterObservationRequest {
                            sector_id: None,
                            ..inspection(&sector, ObservationSituation::Ok)
                        }
                    )
                    .await
            ),
            ("sector_id", "Escolha o setor.".to_string())
        );
        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &world.owner(),
                        inspection(&removed, ObservationSituation::Ok)
                    )
                    .await
            ),
            ("sector_id", "Escolha um setor ativo.".to_string())
        );
        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.stranger(),
                    inspection(&sector, ObservationSituation::Ok)
                )
                .await,
            Err(UseCaseError::NotFound("sector"))
        ));
    }

    #[tokio::test]
    async fn the_responsible_records_on_his_task_without_permissions_and_takes_its_sector() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        let mut task = world.task(&area, &[world.joao]);
        task.place(Some(area.id()), Some(sector.id())).unwrap();
        world
            .store
            .commit(Changes {
                tasks: vec![task.clone()],
                ..Changes::default()
            })
            .await
            .unwrap();
        let other = world.task(&area, &[world.pedro]);
        let joao = world.member(world.joao, &[]);
        let on = |task_id| RegisterObservationRequest {
            task_id: Some(task_id),
            sector_id: None,
            ..inspection(&sector, ObservationSituation::Done)
        };

        let response = usecase(&world).handle(&joao, on(task.id())).await.unwrap();
        let refused = usecase(&world).handle(&joao, on(other.id())).await;
        let unknown = usecase(&world).handle(&joao, on(Uuid::now_v7())).await;
        let inspecting = usecase(&world)
            .handle(&joao, inspection(&sector, ObservationSituation::Ok))
            .await;

        assert_eq!(response.data.record_of(), RecordOf::Task(task.id()));
        assert_eq!(response.data.sector_id(), Some(sector.id()));
        assert!(matches!(refused, Err(UseCaseError::Forbidden(_))));
        assert!(matches!(unknown, Err(UseCaseError::Forbidden(_))));
        assert!(matches!(
            inspecting,
            Err(UseCaseError::Forbidden("observation:create"))
        ));
    }

    /// João's run of today, in the sector.
    fn run_in(world: &World, sector: &Sector) -> RoutineRun {
        let area = world.store.area(sector.area_id()).unwrap();
        let routine = world.routine(&area, &[PersonRef::Member(world.joao)], &[]);
        let run = RoutineRun {
            sector_id: Some(sector.id()),
            ..RoutineRun::of(&routine, today())
        };
        world.store.add_run(run.clone());
        run
    }

    fn on_run(run_id: Uuid, situation: ObservationSituation) -> RegisterObservationRequest {
        RegisterObservationRequest {
            date: None,
            task_id: None,
            routine_run_id: Some(run_id),
            sector_id: None,
            point: None,
            text: "Galinheiro limpo".to_string(),
            situation: Some(situation),
            action: None,
            retry: None,
        }
    }

    #[tokio::test]
    async fn a_responsible_records_on_his_run_without_permissions_and_takes_its_sector() {
        let world = World::new();
        let area = world.area("Criações");
        let sector = world.sector(&area, "Galinheiro", 7, &[]);
        let run = run_in(&world, &sector);
        let done = ObservationSituation::Done;
        let joao = world.member(world.joao, &[]);
        let pedro = world.member(world.pedro, &["routine:update"]);
        let ana = world.member(world.ana, &["observation:create"]);
        let usecase = usecase(&world);

        let his = usecase.handle(&joao, on_run(run.id, done)).await.unwrap();
        let by_ana = usecase.handle(&ana, on_run(run.id, done)).await;
        let by_pedro = usecase.handle(&pedro, on_run(run.id, done)).await;
        let unknown = usecase.handle(&joao, on_run(Uuid::now_v7(), done)).await;
        let missing = usecase.handle(&ana, on_run(Uuid::now_v7(), done)).await;
        let elsewhere = usecase
            .handle(&world.stranger(), on_run(run.id, done))
            .await;

        assert_eq!(his.data.record_of(), RecordOf::RoutineRun(run.id));
        assert_eq!(his.data.sector_id(), Some(sector.id()));
        assert!(by_ana.is_ok());
        for refused in [by_pedro, unknown] {
            assert!(matches!(
                refused,
                Err(UseCaseError::Forbidden("observation:create"))
            ));
        }
        for not_found in [missing, elsewhere] {
            assert!(matches!(
                not_found,
                Err(UseCaseError::NotFound("routine_run"))
            ));
        }
        let action = &world.store.actions()[0];
        assert_eq!(
            action.after.as_ref().unwrap()["record_of"]["kind"],
            "routine_run"
        );
    }

    #[tokio::test]
    async fn a_run_without_a_sector_needs_one_chosen() {
        let world = World::new();
        let area = world.area("Criações");
        let sector = world.sector(&area, "Galinheiro", 7, &[]);
        let routine = world.routine(&area, &[PersonRef::Member(world.joao)], &[]);
        let run = world.run(&routine, today());
        let joao = world.member(world.joao, &[]);
        let done = ObservationSituation::Done;

        let without = usecase(&world).handle(&joao, on_run(run.id, done)).await;
        let chosen = usecase(&world)
            .handle(
                &joao,
                RegisterObservationRequest {
                    sector_id: Some(sector.id()),
                    ..on_run(run.id, done)
                },
            )
            .await
            .unwrap();

        assert_eq!(
            invalid_field(without),
            ("sector_id", "Escolha o setor.".to_string())
        );
        assert_eq!(chosen.data.sector_id(), Some(sector.id()));
        assert_eq!(world.store.observations().len(), 1);
    }

    #[tokio::test]
    async fn a_task_and_a_run_together_are_refused() {
        let world = World::new();
        let area = world.area("Criações");
        let sector = world.sector(&area, "Galinheiro", 7, &[]);
        let run = run_in(&world, &sector);
        let task = world.task(&area, &[world.joao]);
        let both = || RegisterObservationRequest {
            task_id: Some(task.id()),
            ..on_run(run.id, ObservationSituation::Done)
        };

        let result = usecase(&world).handle(&world.owner(), both()).await;
        let without_permission = usecase(&world)
            .handle(&world.member(world.joao, &[]), both())
            .await;

        assert_eq!(
            invalid_field(result),
            (
                "routine_run_id",
                "Envie a tarefa ou a rotina, não as duas.".to_string()
            )
        );
        assert!(matches!(
            without_permission,
            Err(UseCaseError::Forbidden("observation:create"))
        ));
        assert!(world.store.observations().is_empty());
    }

    #[tokio::test]
    async fn a_severe_finding_on_a_run_opens_its_task_in_the_runs_sector() {
        let world = World::new();
        let area = world.area("Criações");
        let sector = world.sector(&area, "Galinheiro", 7, &[world.pedro]);
        let run = run_in(&world, &sector);

        let response = usecase(&world)
            .handle(
                &world.member(world.joao, &[]),
                RegisterObservationRequest {
                    action: Some(action(None)),
                    ..on_run(run.id, ObservationSituation::Severe)
                },
            )
            .await
            .unwrap();

        let opened = response.labels.opened_by(response.data.id()).unwrap();
        assert_eq!(
            (opened.area_id(), opened.sector_id()),
            (Some(area.id()), Some(sector.id()))
        );
        assert_eq!(opened.requester_id(), world.joao);
        assert_eq!(opened.responsible_ids(), [world.pedro]);
        assert_eq!(opened.origin(), TaskOrigin::Observation(response.data.id()));
    }

    #[tokio::test]
    async fn a_responsible_without_any_permission_opens_a_task_from_a_severe_finding_on_his_own() {
        let world = World::new();
        let area = world.area("Silos e Armazenagem");
        let his = world.task(&area, &[world.joao]);
        let joao = world.member(world.joao, &[]);
        let on_task = |action: Option<ActionRequest>| RegisterObservationRequest {
            date: None,
            task_id: Some(his.id()),
            routine_run_id: None,
            sector_id: None,
            point: None,
            text: "Correia rompida".to_string(),
            situation: Some(ObservationSituation::Severe),
            action,
            retry: None,
        };

        let without_action = usecase(&world).handle(&joao, on_task(None)).await;
        let response = usecase(&world)
            .handle(&joao, on_task(Some(action(Some(vec![world.pedro])))))
            .await
            .unwrap();

        assert_eq!(
            invalid_field(without_action),
            (
                "action",
                "Uma observação grave precisa de uma ação.".to_string()
            )
        );
        let opened = response
            .labels
            .opened_by(response.data.id())
            .unwrap()
            .clone();
        assert_eq!(
            (opened.area_id(), opened.sector_id()),
            (Some(area.id()), None)
        );
        assert_eq!(opened.requester_id(), world.joao);
        assert_eq!(opened.responsible_ids(), [world.pedro]);
        assert_eq!(opened.priority(), Priority::High);
        assert_eq!(opened.origin(), TaskOrigin::Observation(response.data.id()));
        assert_eq!(world.store.tasks().len(), 2);
    }

    #[tokio::test]
    async fn without_a_sector_or_a_responsible_the_action_asks_for_one() {
        let world = World::new();
        let area = world.area("Geral");
        let his = world.task(&area, &[world.joao]);

        let result = usecase(&world)
            .handle(
                &world.member(world.joao, &[]),
                RegisterObservationRequest {
                    date: None,
                    task_id: Some(his.id()),
                    routine_run_id: None,
                    sector_id: None,
                    point: None,
                    text: "Lâmpada queimada".to_string(),
                    situation: Some(ObservationSituation::Moderate),
                    action: Some(action(None)),
                    retry: None,
                },
            )
            .await;

        assert_eq!(
            invalid_field(result),
            (
                "action.responsibles",
                "Escolha pelo menos um responsável.".to_string()
            )
        );
        assert!(world.store.observations().is_empty());
        assert_eq!(world.store.tasks().len(), 1);
    }

    #[tokio::test]
    async fn caretakers_who_left_do_not_become_the_default_responsibles() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[world.pedro]);
        world.members.leave(world.company_id, world.pedro);

        let by_default = usecase(&world)
            .handle(
                &world.owner(),
                RegisterObservationRequest {
                    action: Some(action(None)),
                    ..inspection(&sector, ObservationSituation::Moderate)
                },
            )
            .await;
        let chosen = usecase(&world)
            .handle(
                &world.owner(),
                RegisterObservationRequest {
                    action: Some(action(Some(vec![world.joao]))),
                    ..inspection(&sector, ObservationSituation::Moderate)
                },
            )
            .await
            .unwrap();

        assert_eq!(
            invalid_field(by_default),
            (
                "action.responsibles",
                "Escolha pelo menos um responsável.".to_string()
            )
        );
        assert_eq!(world.store.observations().len(), 1);
        assert_eq!(
            chosen
                .labels
                .opened_by(chosen.data.id())
                .unwrap()
                .responsible_ids(),
            [world.joao]
        );
    }

    #[tokio::test]
    async fn the_caretakers_still_members_become_the_default_responsibles() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[world.pedro, world.joao]);
        world.members.leave(world.company_id, world.pedro);

        let response = usecase(&world)
            .handle(
                &world.owner(),
                RegisterObservationRequest {
                    action: Some(action(None)),
                    ..inspection(&sector, ObservationSituation::Moderate)
                },
            )
            .await
            .unwrap();

        assert_eq!(
            response
                .labels
                .opened_by(response.data.id())
                .unwrap()
                .responsible_ids(),
            [world.joao]
        );
    }

    #[tokio::test]
    async fn more_than_ten_action_responsibles_are_refused_on_the_action_field() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        let eleven: Vec<Uuid> = (0..11).map(|_| Uuid::now_v7()).collect();

        let result = usecase(&world)
            .handle(
                &world.owner(),
                RegisterObservationRequest {
                    action: Some(action(Some(eleven))),
                    ..inspection(&sector, ObservationSituation::Severe)
                },
            )
            .await;

        assert_eq!(
            invalid_field(result),
            (
                "action.responsible_ids",
                "Escolha no máximo 10 responsáveis.".to_string()
            )
        );
        assert!(world.store.observations().is_empty());
    }

    #[tokio::test]
    async fn the_text_and_the_point_obey_their_limits() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        let with = |text: String, point: Option<String>| RegisterObservationRequest {
            text,
            point,
            ..inspection(&sector, ObservationSituation::Ok)
        };

        let long_text = usecase(&world)
            .handle(&world.owner(), with("t".repeat(10_001), None))
            .await;
        let long_point = usecase(&world)
            .handle(
                &world.owner(),
                with("Visto".to_string(), Some("p".repeat(201))),
            )
            .await;
        let broken_point = usecase(&world)
            .handle(
                &world.owner(),
                with("Visto".to_string(), Some("tel\nhado".to_string())),
            )
            .await;
        let limits = usecase(&world)
            .handle(
                &world.owner(),
                with(
                    format!("linha 1\n{}", "t".repeat(1_990)),
                    Some("p".repeat(200)),
                ),
            )
            .await;

        assert_eq!(invalid_field(long_text).0, "text");
        assert_eq!(invalid_field(long_point).0, "point");
        assert_eq!(invalid_field(broken_point).0, "point");
        assert!(limits.is_ok());
        assert_eq!(world.store.observations().len(), 1);
    }

    #[tokio::test]
    async fn an_earlier_date_is_kept_and_the_observation_is_recorded_under_it() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);

        let response = usecase(&world)
            .handle(
                &world.owner(),
                RegisterObservationRequest {
                    date: Some(days_from_today(-2)),
                    ..inspection(&sector, ObservationSituation::Ok)
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.date(), days_from_today(-2));
    }

    #[tokio::test]
    async fn the_priority_of_the_action_wins_over_the_one_of_the_situation() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[world.joao]);

        let response = usecase(&world)
            .handle(
                &world.owner(),
                RegisterObservationRequest {
                    action: Some(ActionRequest {
                        priority: Some(Priority::High),
                        ..action(None)
                    }),
                    ..inspection(&sector, ObservationSituation::Minor)
                },
            )
            .await
            .unwrap();

        assert_eq!(
            response
                .labels
                .opened_by(response.data.id())
                .unwrap()
                .priority(),
            Priority::High
        );
    }

    #[tokio::test]
    async fn on_a_task_whose_sector_was_removed_the_observation_and_its_task_go_without_a_sector() {
        let world = World::new();
        let area = world.area("Barracão");
        let oficina = world.sector(&area, "Oficina", 7, &[world.pedro]);
        let mut task = world.task(&area, &[world.joao]);
        task.place(Some(area.id()), Some(oficina.id())).unwrap();
        let mut removed = oficina.clone();
        removed.remove(chrono::Utc::now());
        world
            .store
            .commit(Changes {
                tasks: vec![task.clone()],
                sectors: vec![Stored::Changed(removed)],
                ..Changes::default()
            })
            .await
            .unwrap();

        let response = usecase(&world)
            .handle(
                &world.member(world.joao, &[]),
                RegisterObservationRequest {
                    date: None,
                    task_id: Some(task.id()),
                    routine_run_id: None,
                    sector_id: None,
                    point: None,
                    text: "Bancada quebrada".to_string(),
                    situation: Some(ObservationSituation::Moderate),
                    action: Some(action(Some(vec![world.joao]))),
                    retry: None,
                },
            )
            .await
            .unwrap();
        let removed_chosen = usecase(&world)
            .handle(
                &world.owner(),
                inspection(&oficina, ObservationSituation::Ok),
            )
            .await;

        assert_eq!(response.data.sector_id(), None);
        let opened = response.labels.opened_by(response.data.id()).unwrap();
        assert_eq!(
            (opened.area_id(), opened.sector_id()),
            (Some(area.id()), None)
        );
        assert_eq!(
            invalid_field(removed_chosen),
            ("sector_id", "Escolha um setor ativo.".to_string())
        );
    }

    #[tokio::test]
    async fn a_task_of_another_company_is_not_found_to_a_recorder_with_the_permission() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        let elsewhere = World::new();
        let other_area = elsewhere.area("Geral");
        let foreign = elsewhere.task(&other_area, &[elsewhere.joao]);

        let result = usecase(&world)
            .handle(
                &world.owner(),
                RegisterObservationRequest {
                    task_id: Some(foreign.id()),
                    ..inspection(&sector, ObservationSituation::Ok)
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("task"))));
        assert!(world.store.observations().is_empty());
    }

    #[tokio::test]
    async fn both_audit_records_keep_the_texts_as_personal_fields_and_name_no_subject() {
        let world = World::new();
        let area = world.area("Silos e Armazenagem");
        let silo = world.sector(&area, "Silo 2", 1, &[world.pedro]);

        let response = usecase(&world)
            .handle(
                &world.member(world.ana, &["observation:create"]),
                RegisterObservationRequest {
                    text: "Escada do silo 2 solta".to_string(),
                    action: Some(action(Some(vec![world.joao]))),
                    ..inspection(&silo, ObservationSituation::Severe)
                },
            )
            .await
            .unwrap();

        let actions = world.store.actions();
        assert_eq!(actions.len(), 2);
        let observation = &actions[0];
        assert_eq!(
            (observation.action.as_str(), observation.entity.as_str()),
            ("tasks.observation.register", "observation")
        );
        assert_eq!(observation.entity_id, response.data.id());
        assert!(observation.before.is_none());
        let after = observation.after.as_ref().unwrap();
        assert_eq!(after["text"], "Escada do silo 2 solta");
        assert_eq!(after["point"], "telhado");
        assert_eq!(after["situation"], "severe");
        assert_eq!(after["record_of"]["kind"], "inspection");
        assert_eq!(observation.personal_fields, ["/text", "/point"]);
        assert!(observation.subject_ids.is_empty());
        let opened = &actions[1];
        assert_eq!(
            (opened.action.as_str(), opened.entity.as_str()),
            ("tasks.task.register", "task")
        );
        assert_eq!(
            opened.after.as_ref().unwrap()["origin"]["observation_id"],
            response.data.id().to_string()
        );
        assert_eq!(
            opened.personal_fields,
            ["/title", "/description", "/notes", "/cancel_reason"]
        );
        assert!(opened.subject_ids.is_empty());
    }

    #[tokio::test]
    async fn a_recorder_gets_not_found_for_an_unknown_task_and_a_key_records_nothing() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);

        let unknown = usecase(&world)
            .handle(
                &world.owner(),
                RegisterObservationRequest {
                    task_id: Some(Uuid::now_v7()),
                    ..inspection(&sector, ObservationSituation::Ok)
                },
            )
            .await;
        let key = usecase(&world)
            .handle(
                &integration(world.company_id, &["observation:create"]),
                inspection(&sector, ObservationSituation::Ok),
            )
            .await;

        assert!(matches!(unknown, Err(UseCaseError::NotFound("task"))));
        assert!(matches!(key, Err(UseCaseError::Forbidden(_))));
    }
}
