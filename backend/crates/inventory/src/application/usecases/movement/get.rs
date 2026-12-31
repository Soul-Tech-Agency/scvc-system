use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::movement_labels;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::movement_repository::MovementRepository;
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::Labels;
use crate::enterprise::entities::movement::Movement;

pub struct GetMovementRequest {
    pub id: Uuid,
}

pub struct GetMovementResponse {
    pub data: Movement,
    pub labels: Labels,
}

pub struct GetMovementUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    company_directory: Arc<dyn CompanyDirectory>,
}

impl GetMovementUseCase {
    pub fn new(
        movement_repository: Arc<dyn MovementRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        company_directory: Arc<dyn CompanyDirectory>,
    ) -> Self {
        Self {
            movement_repository,
            product_repository,
            harvest_repository,
            partner_directory,
            company_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetMovementRequest,
    ) -> Result<GetMovementResponse, UseCaseError> {
        actor.require("movement:read")?;

        let movement = self
            .movement_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("movement"))?;
        let labels = movement_labels(
            self.product_repository.as_ref(),
            self.harvest_repository.as_ref(),
            self.partner_directory.as_ref(),
            Some(self.company_directory.as_ref()),
            actor.company_id(),
            std::slice::from_ref(&movement),
        )
        .await?;

        Ok(GetMovementResponse {
            data: movement,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{entry, member, soybean, soybean_harvest};

    #[tokio::test]
    async fn gets_a_movement_with_its_lines_names_and_reversal() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let harvest = soybean_harvest(company_id);
        let joao = Uuid::now_v7();
        let movement = entry(&product, Some(joao), Some(harvest.id()), 1_000, 0);
        let reversal = Movement::reversal(&movement, Utc::now()).unwrap();
        let usecase = GetMovementUseCase::new(
            Arc::new(
                FakeMovementRepository::default()
                    .with_movement(movement.clone())
                    .with_movement(reversal.clone()),
            ),
            Arc::new(FakeProductRepository::with(vec![product.clone()])),
            Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])),
            Arc::new(FakePartnerDirectory::default().with(company_id, joao, "João")),
            Arc::new(FakeCompanyDirectory::default()),
        );

        let response = usecase
            .handle(
                &member(company_id, &["movement:read"]),
                GetMovementRequest { id: movement.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.data.id(), movement.id());
        assert_eq!(response.data.reversed_by_id(), Some(reversal.id()));
        assert_eq!(
            response.labels.product(product.id()).unwrap().name(),
            "Soja"
        );
        assert_eq!(
            response.labels.harvest(harvest.id()).unwrap().name(),
            "Soja 2025/26"
        );
        assert_eq!(response.labels.partner(joao), Some("João"));
    }

    #[tokio::test]
    async fn a_movement_of_another_company_is_not_found() {
        let product = soybean(Uuid::now_v7());
        let movement = entry(&product, None, None, 1_000, 0);
        let usecase = GetMovementUseCase::new(
            Arc::new(FakeMovementRepository::default().with_movement(movement.clone())),
            Arc::new(FakeProductRepository::default()),
            Arc::new(FakeHarvestRepository::default()),
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(FakeCompanyDirectory::default()),
        );

        assert!(matches!(
            usecase
                .handle(
                    &member(Uuid::now_v7(), &["movement:read"]),
                    GetMovementRequest { id: movement.id() }
                )
                .await,
            Err(UseCaseError::NotFound("movement"))
        ));
    }

    #[tokio::test]
    async fn requires_movement_read() {
        let company_id = Uuid::now_v7();
        let usecase = GetMovementUseCase::new(
            Arc::new(FakeMovementRepository::default()),
            Arc::new(FakeProductRepository::default()),
            Arc::new(FakeHarvestRepository::default()),
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(FakeCompanyDirectory::default()),
        );

        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &["stock_balance:read"]),
                    GetMovementRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("movement:read"))
        ));
    }
}
