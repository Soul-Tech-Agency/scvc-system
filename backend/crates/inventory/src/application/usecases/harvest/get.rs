use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::HarvestRepository;
use crate::enterprise::entities::Harvest;

pub(crate) struct GetHarvestRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetHarvestResponse {
    pub(crate) data: Harvest,
}

pub(crate) struct GetHarvestUseCase {
    harvest_repository: Arc<dyn HarvestRepository>,
}

impl GetHarvestUseCase {
    pub(crate) fn new(harvest_repository: Arc<dyn HarvestRepository>) -> Self {
        Self { harvest_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetHarvestRequest,
    ) -> Result<GetHarvestResponse, UseCaseError> {
        actor.require("harvest:read")?;

        let harvest = self
            .harvest_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("harvest"))?;

        Ok(GetHarvestResponse { data: harvest })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{is_not_found, owner};
    use crate::enterprise::entities::harvest::tests::soybean_2025;

    #[tokio::test]
    async fn gets_only_a_harvest_of_the_company() {
        let fake = FakeInventory::new();
        let harvest = soybean_2025(Uuid::now_v7());
        fake.add_harvest(harvest.clone());
        let usecase = GetHarvestUseCase::new(fake.clone());

        let found = usecase
            .handle(
                &owner(harvest.company_id()),
                GetHarvestRequest { id: harvest.id() },
            )
            .await
            .unwrap()
            .data;
        let other = usecase
            .handle(
                &owner(Uuid::now_v7()),
                GetHarvestRequest { id: harvest.id() },
            )
            .await;

        assert_eq!(found, harvest);
        assert!(is_not_found(&other));
    }
}
