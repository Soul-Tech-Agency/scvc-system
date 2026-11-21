use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::snapshot;
use crate::application::repositories::HarvestRepository;
use crate::application::usecases::accepted;
use crate::enterprise::entities::Harvest;

pub(crate) struct RemoveHarvestRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct RemoveHarvestResponse {
    pub(crate) data: Harvest,
}

pub(crate) struct RemoveHarvestUseCase {
    harvest_repository: Arc<dyn HarvestRepository>,
}

impl RemoveHarvestUseCase {
    pub(crate) fn new(harvest_repository: Arc<dyn HarvestRepository>) -> Self {
        Self { harvest_repository }
    }

    pub(crate) async fn handle(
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
        let before = snapshot(&harvest);
        harvest.remove(Utc::now());

        let action =
            ActionPerformed::new(actor, "inventory.harvest.remove", "harvest", harvest.id())
                .before(before)
                .after(snapshot(&harvest));
        accepted(self.harvest_repository.remove(&harvest, &action).await?)?;

        Ok(RemoveHarvestResponse { data: harvest })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{owner, rule_code};
    use crate::enterprise::entities::harvest::tests::soybean_2025;
    use crate::enterprise::entities::stock_balance::BalanceAddress;

    #[tokio::test]
    async fn is_blocked_while_a_balance_in_it_is_not_zero() {
        let fake = FakeInventory::new();
        let harvest = soybean_2025(Uuid::now_v7());
        fake.add_harvest(harvest.clone());
        let address = BalanceAddress {
            company_id: harvest.company_id(),
            product_id: Uuid::now_v7(),
            owner_id: None,
            harvest_id: Some(harvest.id()),
        };
        fake.set_balance(address, 10, 0);
        let usecase = RemoveHarvestUseCase::new(fake.clone());

        let blocked = usecase
            .handle(
                &owner(harvest.company_id()),
                RemoveHarvestRequest { id: harvest.id() },
            )
            .await;
        fake.set_balance(address, 0, 0);
        let removed = usecase
            .handle(
                &owner(harvest.company_id()),
                RemoveHarvestRequest { id: harvest.id() },
            )
            .await;

        assert_eq!(rule_code(&blocked), Some("harvest_has_stock"));
        assert!(removed.unwrap().data.deleted_at().is_some());
    }
}
