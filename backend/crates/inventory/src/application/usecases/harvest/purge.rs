use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::harvest_json;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::usecases::rule;
use crate::enterprise::entities::harvest::Harvest;

pub struct PurgeHarvestRequest {
    pub id: Uuid,
}

pub struct PurgeHarvestResponse {
    pub data: Harvest,
}

pub struct PurgeHarvestUseCase {
    harvest_repository: Arc<dyn HarvestRepository>,
}

impl PurgeHarvestUseCase {
    pub fn new(harvest_repository: Arc<dyn HarvestRepository>) -> Self {
        Self { harvest_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeHarvestRequest,
    ) -> Result<PurgeHarvestResponse, UseCaseError> {
        actor.require_owner()?;

        let harvest = self
            .harvest_repository
            .find_any(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("harvest"))?;
        if self
            .harvest_repository
            .in_use(actor.company_id(), harvest.id())
            .await?
        {
            return Err(rule(
                "harvest_in_use",
                "A safra já foi usada em movimentos de estoque e não pode ser apagada.",
            ));
        }

        let action =
            ActionPerformed::new(actor, "inventory.harvest.purge", "harvest", harvest.id())
                .before(harvest_json(&harvest));
        self.harvest_repository.purge(&harvest, &action).await?;

        Ok(PurgeHarvestResponse { data: harvest })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::usecases::fixtures::{member, owner, soybean_harvest};

    #[tokio::test]
    async fn purges_a_harvest_no_movement_used() {
        let company_id = Uuid::now_v7();
        let mut harvest = soybean_harvest(company_id);
        harvest.remove();
        let repository = Arc::new(FakeHarvestRepository::with(vec![harvest.clone()]));

        let purged = PurgeHarvestUseCase::new(repository.clone())
            .handle(&owner(company_id), PurgeHarvestRequest { id: harvest.id() })
            .await
            .unwrap()
            .data;

        assert_eq!(purged, harvest);
        assert!(repository.stored(harvest.id()).is_none());
        let action = &repository.actions()[0];
        assert_eq!(action.action, "inventory.harvest.purge");
        assert!(action.after.is_none());
    }

    #[tokio::test]
    async fn refuses_a_harvest_a_movement_used() {
        let company_id = Uuid::now_v7();
        let harvest = soybean_harvest(company_id);
        let repository =
            Arc::new(FakeHarvestRepository::with(vec![harvest.clone()]).used(harvest.id()));

        assert!(matches!(
            PurgeHarvestUseCase::new(repository)
                .handle(&owner(company_id), PurgeHarvestRequest { id: harvest.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "harvest_in_use",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn only_the_owner_purges() {
        let company_id = Uuid::now_v7();
        let harvest = soybean_harvest(company_id);

        assert!(matches!(
            PurgeHarvestUseCase::new(Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])))
                .handle(
                    &member(company_id, &["harvest:delete"]),
                    PurgeHarvestRequest { id: harvest.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
    }
}
