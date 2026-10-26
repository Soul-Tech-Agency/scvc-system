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
            ActionPerformed::new(actor, "tasks.company_purged", "company", actor.company_id())
                .after(json!({
                    "areas": counts.areas,
                    "sectors": counts.sectors,
                    "tasks": counts.tasks,
                    "observations": counts.observations,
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
    use crate::enterprise::value_objects::brasilia::today;
    use crate::enterprise::value_objects::observation_situation::ObservationSituation;

    fn usecase(world: &World) -> PurgeCompanyDataUseCase {
        PurgeCompanyDataUseCase::new(world.store.clone())
    }

    #[tokio::test]
    async fn purges_every_area_sector_task_and_observation_of_the_company_once() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        world.task(&area, &[world.joao]);
        world.observation(&sector, today(), ObservationSituation::Ok);
        let other = World::new();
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
            })
        );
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
