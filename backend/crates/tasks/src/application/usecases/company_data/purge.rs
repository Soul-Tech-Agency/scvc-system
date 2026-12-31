use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::company_data_repository::{
    CompanyDataCounts, CompanyDataRepository,
};
use crate::application::usecases::require_system;
use crate::enterprise::entities::attachment::company_folder;

pub struct PurgeCompanyDataRequest {
    pub inbox: InboxEntry,
}

pub struct PurgeCompanyDataResponse {
    pub data: Option<CompanyDataCounts>,
}

pub struct PurgeCompanyDataUseCase {
    company_data_repository: Arc<dyn CompanyDataRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl PurgeCompanyDataUseCase {
    pub fn new(
        company_data_repository: Arc<dyn CompanyDataRepository>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            company_data_repository,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeCompanyDataRequest,
    ) -> Result<PurgeCompanyDataResponse, UseCaseError> {
        require_system(actor.caller())?;

        self.file_storage
            .delete_prefix(&company_folder(actor.company_id()))
            .await?;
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
            ActionPerformed::new(actor, "tasks.company_purged", "company", actor.company_id())
                .after(json!({
                    "areas": counts.areas,
                    "sectors": counts.sectors,
                    "tasks": counts.tasks,
                    "observations": counts.observations,
                    "attachments": counts.attachments,
                    "steps": counts.steps,
                    "comments": counts.comments,
                    "task_events": counts.task_events,
                    "files": counts.files,
                    "routines": counts.routines,
                    "routine_runs": counts.routine_runs,
                    "write_idempotency": counts.write_idempotency,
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
    use crate::application::usecases::fixtures::{World, inbox, system};
    use crate::enterprise::entities::task_step::TaskStep;
    use crate::enterprise::value_objects::brasilia::today;
    use crate::enterprise::value_objects::observation_situation::ObservationSituation;
    use crate::enterprise::value_objects::person_ref::PersonRef;
    use uuid::Uuid;

    fn usecase(world: &World) -> PurgeCompanyDataUseCase {
        PurgeCompanyDataUseCase::new(world.store.clone(), world.storage.clone())
    }

    #[tokio::test]
    async fn purges_every_area_sector_task_and_observation_of_the_company_once() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        let task = world.task(&area, &[world.joao]);
        world.store.add_step(
            TaskStep::new(world.company_id, task.id(), "Medir o vão", world.joao).unwrap(),
        );
        let observation = world.observation(&sector, today(), ObservationSituation::Ok);
        let photo = world.photo(&observation, world.ana);
        let routine = world.routine(&area, &[PersonRef::Member(world.joao)], &[]);
        world.run(&routine, today());
        let other = World::new();
        let other_key = format!("tasks/{}/{}", other.company_id, Uuid::now_v7());
        world.storage.insert(&other_key, b"other");
        let kept = other.area("Geral");
        world.store.add_area(kept.clone());
        let entry = inbox("tasks.CompanyPurged");

        let first = usecase(&world)
            .handle(
                &system(world.company_id),
                PurgeCompanyDataRequest { inbox: entry },
            )
            .await
            .unwrap();
        let again = usecase(&world)
            .handle(
                &system(world.company_id),
                PurgeCompanyDataRequest { inbox: entry },
            )
            .await
            .unwrap();

        assert_eq!(
            first.data,
            Some(CompanyDataCounts {
                areas: 1,
                sectors: 1,
                tasks: 1,
                observations: 1,
                attachments: 1,
                steps: 1,
                comments: 0,
                task_events: 0,
                files: 0,
                routines: 1,
                routine_runs: 1,
                write_idempotency: 0,
            })
        );
        assert!(world.store.steps().is_empty());
        assert!(world.store.routines().is_empty());
        assert!(world.store.runs().is_empty());
        assert!(world.store.attachments().is_empty());
        assert!(world.storage.object(&photo.key()).is_none());
        assert_eq!(world.storage.keys(), [other_key]);
        assert_eq!(again.data, None);
        assert!(world.store.tasks().is_empty());
        assert!(world.store.observations().is_empty());
        assert!(world.store.area(area.id()).is_none());
        assert!(world.store.area(kept.id()).is_some());
        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "tasks.company_purged");
        assert_eq!(actions[0].after.as_ref().unwrap()["tasks"], 1);
        assert!(actions[0].personal_fields.is_empty());
    }

    #[tokio::test]
    async fn a_storage_failure_keeps_the_rows_for_the_retry() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        let observation = world.observation(&sector, today(), ObservationSituation::Ok);
        let photo = world.photo(&observation, world.ana);
        world.storage.fail_deletes(true);
        let entry = inbox("tasks.CompanyPurged");

        let failed = usecase(&world)
            .handle(
                &system(world.company_id),
                PurgeCompanyDataRequest { inbox: entry },
            )
            .await;
        world.storage.fail_deletes(false);
        let retried = usecase(&world)
            .handle(
                &system(world.company_id),
                PurgeCompanyDataRequest { inbox: entry },
            )
            .await
            .unwrap();

        assert!(matches!(failed, Err(UseCaseError::Gateway { .. })));
        assert_eq!(retried.data.unwrap().attachments, 1);
        assert!(world.storage.object(&photo.key()).is_none());
        assert!(world.store.attachments().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.owner(),
                    PurgeCompanyDataRequest {
                        inbox: inbox("tasks.CompanyPurged")
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
