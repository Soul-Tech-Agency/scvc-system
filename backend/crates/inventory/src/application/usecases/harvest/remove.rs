use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::harvest_json;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::usecases::rule;
use crate::enterprise::entities::harvest::Harvest;

pub struct RemoveHarvestRequest {
    pub id: Uuid,
}

pub struct RemoveHarvestResponse {
    pub data: Harvest,
}

pub struct RemoveHarvestUseCase {
    harvest_repository: Arc<dyn HarvestRepository>,
}

impl RemoveHarvestUseCase {
    pub fn new(harvest_repository: Arc<dyn HarvestRepository>) -> Self {
        Self { harvest_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveHarvestRequest,
    ) -> Result<RemoveHarvestResponse, UseCaseError> {
        actor.require("harvest:delete")?;

        let mut harvest = self
            .harvest_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("harvest"))?;
        if self
            .harvest_repository
            .has_stock(actor.company_id(), harvest.id())
            .await?
        {
            return Err(rule(
                "harvest_has_stock",
                "A safra ainda tem estoque. Zere os saldos dela antes de remover.",
            ));
        }

        let before = harvest_json(&harvest);
        harvest.remove();
        let action =
            ActionPerformed::new(actor, "inventory.harvest.remove", "harvest", harvest.id())
                .before(before)
                .after(harvest_json(&harvest));
        self.harvest_repository.save(&harvest, &action).await?;

        Ok(RemoveHarvestResponse { data: harvest })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::usecases::fixtures::{member, soybean_harvest};

    #[tokio::test]
    async fn removes_a_harvest_without_stock() {
        let company_id = Uuid::now_v7();
        let harvest = soybean_harvest(company_id);
        let repository = Arc::new(FakeHarvestRepository::with(vec![harvest.clone()]));

        let removed = RemoveHarvestUseCase::new(repository.clone())
            .handle(
                &member(company_id, &["harvest:delete"]),
                RemoveHarvestRequest { id: harvest.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(removed.is_removed());
        assert_eq!(repository.actions()[0].action, "inventory.harvest.remove");
    }

    #[tokio::test]
    async fn is_blocked_while_a_balance_is_not_zero() {
        let company_id = Uuid::now_v7();
        let harvest = soybean_harvest(company_id);
        let repository = Arc::new(
            FakeHarvestRepository::with(vec![harvest.clone()]).holding_stock(harvest.id()),
        );

        assert!(matches!(
            RemoveHarvestUseCase::new(repository.clone())
                .handle(
                    &member(company_id, &["harvest:delete"]),
                    RemoveHarvestRequest { id: harvest.id() }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "harvest_has_stock",
                ..
            }))
        ));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn requires_harvest_delete() {
        let company_id = Uuid::now_v7();
        let harvest = soybean_harvest(company_id);

        assert!(matches!(
            RemoveHarvestUseCase::new(Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])))
                .handle(
                    &member(company_id, &["harvest:update"]),
                    RemoveHarvestRequest { id: harvest.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("harvest:delete"))
        ));
    }

    #[tokio::test]
    async fn a_removal_that_finds_stock_committed_meanwhile_is_a_conflict_and_writes_nothing() {
        let company_id = Uuid::now_v7();
        let harvest = soybean_harvest(company_id);
        let repository = Arc::new(
            FakeHarvestRepository::with(vec![harvest.clone()]).with_stock_arriving(harvest.id()),
        );

        let result = RemoveHarvestUseCase::new(repository.clone())
            .handle(
                &member(company_id, &["harvest:delete"]),
                RemoveHarvestRequest { id: harvest.id() },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
        assert!(!repository.stored(harvest.id()).unwrap().is_removed());
        assert!(repository.actions().is_empty());
    }
}
