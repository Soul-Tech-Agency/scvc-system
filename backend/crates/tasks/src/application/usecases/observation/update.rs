use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    ActionRequest, Opening, PERSONAL_FIELDS, active_sector, check_action, labels_of,
    observation_state, open_task,
};
use crate::application::repositories::traits::observation_repository::ObservationRepository;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::responsibles;
use crate::enterprise::entities::observation::Observation;
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::observation_situation::ObservationSituation;

pub struct UpdateObservationRequest {
    pub id: Uuid,
    pub date: Option<NaiveDate>,
    pub sector_id: Option<Option<Uuid>>,
    pub point: Option<Option<String>>,
    pub text: Option<String>,
    pub situation: Option<ObservationSituation>,
    pub action: Option<ActionRequest>,
}

pub struct UpdateObservationResponse {
    pub data: Observation,
    pub labels: Labels,
}

pub struct UpdateObservationUseCase {
    lookups: Lookups,
    observation_repository: Arc<dyn ObservationRepository>,
    unit_of_work: Arc<dyn UnitOfWork>,
}

impl UpdateObservationUseCase {
    pub fn new(
        lookups: Lookups,
        observation_repository: Arc<dyn ObservationRepository>,
        unit_of_work: Arc<dyn UnitOfWork>,
    ) -> Self {
        Self {
            lookups,
            observation_repository,
            unit_of_work,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateObservationRequest,
    ) -> Result<UpdateObservationResponse, UseCaseError> {
        actor.require("observation:update")?;

        let company_id = actor.company_id();
        let before = self
            .observation_repository
            .find(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("observation"))?;
        let mut observation = before.clone();
        if let Some(date) = request.date {
            observation.set_date(date, today())?;
        }
        if let Some(point) = request.point.as_ref() {
            observation.set_point(point.as_deref())?;
        }
        if let Some(text) = request.text.as_deref() {
            observation.set_text(text)?;
        }
        if let Some(situation) = request.situation {
            observation.set_situation(situation);
        }
        if let Some(sector_id) = request.sector_id
            && sector_id != before.sector_id()
        {
            if let Some(sector_id) = sector_id {
                active_sector(&self.lookups, company_id, sector_id).await?;
            }
            observation.set_sector(sector_id)?;
        }
        let opened = self
            .lookups
            .tasks
            .opened_by(company_id, &[observation.id()])
            .await?
            .into_iter()
            .next();
        check_action(
            observation.situation(),
            request.action.as_ref(),
            opened.as_ref(),
        )?;

        let mut changes = Changes::default();
        if observation != before {
            changes
                .observations
                .push(Stored::Changed(observation.clone()));
            changes.actions.push(
                ActionPerformed::new(
                    actor,
                    "tasks.observation.update",
                    "observation",
                    observation.id(),
                )
                .before(observation_state(&before))
                .after(observation_state(&observation))
                .personal_fields(PERSONAL_FIELDS),
            );
        }
        if let Some(action) = request.action.as_ref() {
            let sector = match observation.sector_id() {
                Some(sector_id) => Some(active_sector(&self.lookups, company_id, sector_id).await?),
                None => None,
            };
            let record_task = match observation.record_of().task_id() {
                Some(task_id) => self.lookups.tasks.find(company_id, task_id).await?,
                None => None,
            };
            let opened = open_task(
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
            changes.without_login = responsibles::without_login(
                &self.lookups,
                company_id,
                opened.task.responsibles(),
                today(),
            )
            .await?;
            changes.new_tasks.push(opened);
        }
        if !changes.actions.is_empty() || !changes.new_tasks.is_empty() {
            self.unit_of_work.commit(changes).await?;
        }

        let labels = labels_of(&self.lookups, actor, std::slice::from_ref(&observation)).await?;
        Ok(UpdateObservationResponse {
            data: observation,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{World, days_from_today};
    use crate::enterprise::value_objects::priority::Priority;

    fn usecase(world: &World) -> UpdateObservationUseCase {
        UpdateObservationUseCase::new(world.lookups(), world.store.clone(), world.store.clone())
    }

    fn change(id: Uuid) -> UpdateObservationRequest {
        UpdateObservationRequest {
            id,
            date: None,
            sector_id: None,
            point: None,
            text: None,
            situation: None,
            action: None,
        }
    }

    fn action() -> ActionRequest {
        ActionRequest {
            title: "Limpar a calha".to_string(),
            responsibles: None,
            responsible_ids: None,
            deadline: None,
            priority: Some(Priority::High),
        }
    }

    #[tokio::test]
    async fn edits_the_fields_and_records_before_and_after() {
        let world = World::new();
        let area = world.area("Barracão");
        let oficina = world.sector(&area, "Oficina", 7, &[]);
        let deposito = world.sector(&area, "Depósito", 7, &[]);
        let observation = world.observation(&oficina, today(), ObservationSituation::Ok);

        let response = usecase(&world)
            .handle(
                &world.member(world.joao, &["observation:update"]),
                UpdateObservationRequest {
                    date: Some(days_from_today(-1)),
                    sector_id: Some(Some(deposito.id())),
                    point: Some(Some("calha".to_string())),
                    text: Some("Calha entupida".to_string()),
                    situation: Some(ObservationSituation::Minor),
                    ..change(observation.id())
                },
            )
            .await
            .unwrap();

        let updated = response.data;
        assert_eq!(updated.date(), days_from_today(-1));
        assert_eq!(updated.sector_id(), Some(deposito.id()));
        assert_eq!(updated.point(), Some("calha"));
        assert_eq!(updated.situation(), ObservationSituation::Minor);
        assert_eq!(
            world.store.observation(observation.id()).unwrap().version(),
            1
        );
        assert_eq!(world.store.actions()[0].action, "tasks.observation.update");
    }

    #[tokio::test]
    async fn an_action_opens_a_task_once_with_the_authors_name_as_requester() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[world.pedro]);
        let observation = world.observation(&sector, today(), ObservationSituation::Moderate);
        let editor = world.member(world.joao, &["observation:update"]);

        let response = usecase(&world)
            .handle(
                &editor,
                UpdateObservationRequest {
                    action: Some(action()),
                    ..change(observation.id())
                },
            )
            .await
            .unwrap();
        let again = usecase(&world)
            .handle(
                &editor,
                UpdateObservationRequest {
                    action: Some(action()),
                    ..change(observation.id())
                },
            )
            .await;

        let task = response.labels.opened_by(observation.id()).unwrap();
        assert_eq!(task.requester_id(), world.ana);
        assert_eq!(task.responsible_ids(), [world.pedro]);
        assert_eq!(task.priority(), Priority::High);
        assert!(matches!(
            again,
            Err(UseCaseError::Domain(DomainError::Invalid { field: "action", message }))
                if message == format!("Esta observação já abriu a tarefa nº {}.", task.number())
        ));
    }

    #[tokio::test]
    async fn turning_severe_needs_an_action_unless_a_task_was_opened() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[world.pedro]);
        let observation = world.observation(&sector, today(), ObservationSituation::Minor);

        let refused = usecase(&world)
            .handle(
                &world.owner(),
                UpdateObservationRequest {
                    situation: Some(ObservationSituation::Severe),
                    ..change(observation.id())
                },
            )
            .await;
        usecase(&world)
            .handle(
                &world.owner(),
                UpdateObservationRequest {
                    action: Some(action()),
                    ..change(observation.id())
                },
            )
            .await
            .unwrap();
        let severe = usecase(&world)
            .handle(
                &world.owner(),
                UpdateObservationRequest {
                    situation: Some(ObservationSituation::Severe),
                    ..change(observation.id())
                },
            )
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "action",
                ..
            }))
        ));
        assert!(severe.is_ok());
        let task = &world.store.tasks()[0];
        assert_eq!(task.priority(), Priority::High);
    }

    fn invalid_of(
        result: Result<UpdateObservationResponse, UseCaseError>,
    ) -> (&'static str, String) {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => (field, message),
            Err(other) => panic!("expected invalid, got {other:?}"),
            Ok(_) => panic!("expected invalid, got an observation"),
        }
    }

    #[tokio::test]
    async fn the_audit_keeps_before_and_after_with_the_text_and_the_point_as_personal() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        let observation = world.observation(&sector, today(), ObservationSituation::Ok);

        usecase(&world)
            .handle(
                &world.member(world.joao, &["observation:update"]),
                UpdateObservationRequest {
                    text: Some("Calha entupida".to_string()),
                    point: Some(Some("calha".to_string())),
                    ..change(observation.id())
                },
            )
            .await
            .unwrap();

        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        let action = &actions[0];
        assert_eq!(
            (action.action.as_str(), action.entity.as_str()),
            ("tasks.observation.update", "observation")
        );
        assert_eq!(action.entity_id, observation.id());
        let (before, after) = (
            action.before.as_ref().unwrap(),
            action.after.as_ref().unwrap(),
        );
        assert_eq!(before["text"], "Visto na ronda");
        assert_eq!(before["point"], serde_json::Value::Null);
        assert_eq!(after["text"], "Calha entupida");
        assert_eq!(after["point"], "calha");
        assert_eq!(action.personal_fields, ["/text", "/point"]);
        assert!(action.subject_ids.is_empty());
    }

    #[tokio::test]
    async fn the_sector_must_be_active_and_of_the_company_and_the_texts_keep_their_limits() {
        let world = World::new();
        let area = world.area("Barracão");
        let oficina = world.sector(&area, "Oficina", 7, &[]);
        let mut gone = world.sector(&area, "Antigo", 7, &[]);
        gone.remove(chrono::Utc::now());
        world
            .store
            .commit(Changes {
                sectors: vec![Stored::Changed(gone.clone())],
                ..Changes::default()
            })
            .await
            .unwrap();
        let elsewhere = World::new();
        let other_area = elsewhere.area("Geral");
        let foreign = elsewhere.sector(&other_area, "Oficina", 7, &[]);
        let observation = world.observation(&oficina, today(), ObservationSituation::Ok);
        let edit = |request: UpdateObservationRequest| {
            let usecase = usecase(&world);
            let owner = world.owner();
            async move { usecase.handle(&owner, request).await }
        };

        let removed = edit(UpdateObservationRequest {
            sector_id: Some(Some(gone.id())),
            ..change(observation.id())
        })
        .await;
        let other_company = edit(UpdateObservationRequest {
            sector_id: Some(Some(foreign.id())),
            ..change(observation.id())
        })
        .await;
        let future = edit(UpdateObservationRequest {
            date: Some(days_from_today(1)),
            ..change(observation.id())
        })
        .await;
        let blank = edit(UpdateObservationRequest {
            text: Some("  ".to_string()),
            ..change(observation.id())
        })
        .await;
        let long = edit(UpdateObservationRequest {
            text: Some("t".repeat(10_001)),
            ..change(observation.id())
        })
        .await;
        let long_point = edit(UpdateObservationRequest {
            point: Some(Some("p".repeat(201))),
            ..change(observation.id())
        })
        .await;

        assert_eq!(
            invalid_of(removed),
            ("sector_id", "Escolha um setor ativo.".to_string())
        );
        assert!(matches!(
            other_company,
            Err(UseCaseError::NotFound("sector"))
        ));
        assert_eq!(
            invalid_of(future),
            ("date", "A data não pode ser no futuro.".to_string())
        );
        assert_eq!(
            invalid_of(blank),
            ("text", "Descreva o que foi visto.".to_string())
        );
        assert_eq!(invalid_of(long).0, "text");
        assert_eq!(invalid_of(long_point).0, "point");
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn the_point_is_cleared_with_null_and_a_task_record_may_lose_its_sector() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        let task = world.task(&area, &[world.joao]);
        let on_task = crate::enterprise::entities::observation::Observation::new(
            crate::enterprise::entities::observation::NewObservation {
                company_id: world.company_id,
                date: None,
                record_of: crate::enterprise::value_objects::record_of::RecordOf::Task(task.id()),
                sector_id: Some(sector.id()),
                point: Some("bancada"),
                text: "Feito",
                situation: ObservationSituation::Done,
                author_id: world.joao,
            },
            today(),
        )
        .unwrap();
        world.store.add_observation(on_task.clone());

        let response = usecase(&world)
            .handle(
                &world.owner(),
                UpdateObservationRequest {
                    sector_id: Some(None),
                    point: Some(None),
                    ..change(on_task.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.sector_id(), None);
        assert_eq!(response.data.point(), None);
    }

    #[tokio::test]
    async fn changing_the_situation_later_leaves_the_task_it_opened_as_it_was() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[world.pedro]);
        let observation = world.observation(&sector, today(), ObservationSituation::Moderate);
        usecase(&world)
            .handle(
                &world.owner(),
                UpdateObservationRequest {
                    action: Some(action()),
                    ..change(observation.id())
                },
            )
            .await
            .unwrap();
        let opened_before = world.store.tasks()[0].clone();

        let response = usecase(&world)
            .handle(
                &world.owner(),
                UpdateObservationRequest {
                    situation: Some(ObservationSituation::Ok),
                    ..change(observation.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.situation(), ObservationSituation::Ok);
        let opened_after = world.store.task(opened_before.id()).unwrap();
        assert_eq!(opened_after.priority(), opened_before.priority());
        assert_eq!(opened_after.status(), opened_before.status());
        assert_eq!(opened_after.version(), opened_before.version());
        assert_eq!(world.store.tasks().len(), 1);
    }

    #[tokio::test]
    async fn an_observation_of_another_company_is_not_found_to_its_owner() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        let observation = world.observation(&sector, today(), ObservationSituation::Ok);

        let result = usecase(&world)
            .handle(
                &world.stranger(),
                UpdateObservationRequest {
                    text: Some("Outra".to_string()),
                    ..change(observation.id())
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("observation"))));
        assert_eq!(
            world.store.observation(observation.id()).unwrap().text(),
            "Visto na ronda"
        );
    }

    #[tokio::test]
    async fn the_author_without_observation_update_edits_nothing() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        let observation = world.observation(&sector, today(), ObservationSituation::Ok);

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.member(world.ana, &["observation:create"]),
                    UpdateObservationRequest {
                        text: Some("Outra".to_string()),
                        ..change(observation.id())
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("observation:update"))
        ));
    }

    #[tokio::test]
    async fn an_unchanged_observation_writes_nothing_and_an_inspection_keeps_a_sector() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        let observation = world.observation(&sector, today(), ObservationSituation::Ok);

        usecase(&world)
            .handle(
                &world.owner(),
                UpdateObservationRequest {
                    text: Some(observation.text().to_string()),
                    ..change(observation.id())
                },
            )
            .await
            .unwrap();
        let cleared = usecase(&world)
            .handle(
                &world.owner(),
                UpdateObservationRequest {
                    sector_id: Some(None),
                    ..change(observation.id())
                },
            )
            .await;

        assert!(world.store.actions().is_empty());
        assert!(matches!(
            cleared,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "sector_id",
                ..
            }))
        ));
    }
}
