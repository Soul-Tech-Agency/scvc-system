use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    ActionRequest, Opening, PERSONAL_FIELDS, active_sector, check_action, invalid, labels_of,
    observation_state, open_task,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::enterprise::entities::observation::{NewObservation, Observation};
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::observation_situation::ObservationSituation;
use crate::enterprise::value_objects::record_of::RecordOf;

pub struct RegisterObservationRequest {
    pub date: Option<NaiveDate>,
    pub task_id: Option<Uuid>,
    pub sector_id: Option<Uuid>,
    pub point: Option<String>,
    pub text: String,
    pub situation: Option<ObservationSituation>,
    pub action: Option<ActionRequest>,
}

pub struct RegisterObservationResponse {
    pub data: Observation,
    pub labels: Labels,
}

pub struct RegisterObservationUseCase {
    lookups: Lookups,
    unit_of_work: Arc<dyn UnitOfWork>,
}

impl RegisterObservationUseCase {
    pub fn new(lookups: Lookups, unit_of_work: Arc<dyn UnitOfWork>) -> Self {
        Self {
            lookups,
            unit_of_work,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterObservationRequest,
    ) -> Result<RegisterObservationResponse, UseCaseError> {
        let author_id = actor.caller().require_user()?;
        let company_id = actor.company_id();
        let record_task = match request.task_id {
            None => {
                actor.require("observation:create")?;
                None
            }
            Some(task_id) => {
                let task = self.lookups.tasks.find(company_id, task_id).await?;
                match task {
                    Some(task)
                        if actor.has("observation:create") || task.is_responsible(author_id) =>
                    {
                        Some(task)
                    }
                    None if actor.has("observation:create") => {
                        return Err(UseCaseError::NotFound("task"));
                    }
                    _ => return Err(UseCaseError::Forbidden("observation:create")),
                }
            }
        };

        let situation = request
            .situation
            .ok_or_else(|| invalid("situation", "Escolha a situação."))?;
        let sector = match (request.sector_id, &record_task) {
            (Some(sector_id), _) => {
                Some(active_sector(&self.lookups, company_id, sector_id).await?)
            }
            (None, Some(task)) => match task.sector_id() {
                Some(sector_id) => self
                    .lookups
                    .sectors
                    .find(company_id, sector_id)
                    .await?
                    .filter(|sector| !sector.is_removed()),
                None => None,
            },
            (None, None) => None,
        };
        let observation = Observation::new(
            NewObservation {
                company_id,
                date: request.date,
                record_of: record_task
                    .as_ref()
                    .map_or(RecordOf::Inspection, |task| RecordOf::Task(task.id())),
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
            ..Changes::default()
        };
        if let Some(action) = request.action.as_ref() {
            let (task, audit) = open_task(
                &self.lookups,
                actor,
                Opening {
                    observation: &observation,
                    action,
                    sector: sector.as_ref(),
                    record_task: record_task.as_ref(),
                },
            )
            .await?;
            changes.tasks.push(Stored::New(task));
            changes.actions.push(audit);
        }
        self.unit_of_work.commit(changes).await?;

        let labels = labels_of(
            &self.lookups,
            company_id,
            std::slice::from_ref(&observation),
        )
        .await?;
        Ok(RegisterObservationResponse {
            data: observation,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{World, days_from_today, integration};
    use crate::enterprise::entities::sector::Sector;
    use crate::enterprise::value_objects::priority::Priority;
    use crate::enterprise::value_objects::task_origin::TaskOrigin;
    use crate::enterprise::value_objects::task_status::TaskStatus;

    fn usecase(world: &World) -> RegisterObservationUseCase {
        RegisterObservationUseCase::new(world.lookups(), world.store.clone())
    }

    fn inspection(sector: &Sector, situation: ObservationSituation) -> RegisterObservationRequest {
        RegisterObservationRequest {
            date: None,
            task_id: None,
            sector_id: Some(sector.id()),
            point: Some("telhado".to_string()),
            text: "Goteira sobre os sacos de adubo".to_string(),
            situation: Some(situation),
            action: None,
        }
    }

    fn action(responsibles: Option<Vec<Uuid>>) -> ActionRequest {
        ActionRequest {
            title: "Fixar a escada".to_string(),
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
            (area.id(), Some(silo.id()))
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
                "action.responsible_ids",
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
        task.place(area.id(), Some(sector.id()));
        world
            .store
            .commit(Changes {
                tasks: vec![Stored::Changed(task.clone())],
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
