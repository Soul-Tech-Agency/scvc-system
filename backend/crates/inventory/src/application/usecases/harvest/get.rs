use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::enterprise::entities::harvest::Harvest;

pub struct GetHarvestRequest {
    pub id: Uuid,
}

pub struct GetHarvestResponse {
    pub data: Harvest,
}

pub struct GetHarvestUseCase {
    harvest_repository: Arc<dyn HarvestRepository>,
}

impl GetHarvestUseCase {
    pub fn new(harvest_repository: Arc<dyn HarvestRepository>) -> Self {
        Self { harvest_repository }
    }

    pub async fn handle(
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
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::usecases::fixtures::{member, soybean_harvest};

    #[tokio::test]
    async fn gets_a_harvest_of_the_company() {
        let company_id = Uuid::now_v7();
        let harvest = soybean_harvest(company_id);

        let found =
            GetHarvestUseCase::new(Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])))
                .handle(
                    &member(company_id, &["harvest:read"]),
                    GetHarvestRequest { id: harvest.id() },
                )
                .await
                .unwrap()
                .data;

        assert_eq!(found, harvest);
    }

    #[tokio::test]
    async fn a_removed_harvest_or_one_of_another_company_is_not_found() {
        let company_id = Uuid::now_v7();
        let mut removed = soybean_harvest(company_id);
        removed.remove();
        let elsewhere = soybean_harvest(Uuid::now_v7());
        let usecase = GetHarvestUseCase::new(Arc::new(FakeHarvestRepository::with(vec![
            removed.clone(),
            elsewhere.clone(),
        ])));

        for id in [removed.id(), elsewhere.id()] {
            assert!(matches!(
                usecase
                    .handle(
                        &member(company_id, &["harvest:read"]),
                        GetHarvestRequest { id }
                    )
                    .await,
                Err(UseCaseError::NotFound("harvest"))
            ));
        }
    }

    #[tokio::test]
    async fn requires_harvest_read() {
        let company_id = Uuid::now_v7();
        let harvest = soybean_harvest(company_id);

        assert!(matches!(
            GetHarvestUseCase::new(Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])))
                .handle(
                    &member(company_id, &[]),
                    GetHarvestRequest { id: harvest.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("harvest:read"))
        ));
    }
}
