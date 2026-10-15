use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::label_ids;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};
use crate::enterprise::entities::board_price::BoardPrice;

pub struct GetBoardPriceRequest {
    pub id: Uuid,
}

pub struct GetBoardPriceResponse {
    pub data: BoardPrice,
    pub labels: Labels,
}

pub struct GetBoardPriceUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetBoardPriceUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetBoardPriceRequest,
    ) -> Result<GetBoardPriceResponse, UseCaseError> {
        actor.require("board_price:read")?;

        let entry = self
            .repositories
            .board_prices
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("board_price"))?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&entry)),
        )
        .await?;

        Ok(GetBoardPriceResponse {
            data: entry,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    #[tokio::test]
    async fn gets_an_entry_of_the_company() {
        let kit = Kit::new();
        let entry = kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
        let usecase = GetBoardPriceUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert_eq!(
            usecase
                .handle(
                    &kit.member(&["board_price:read"]),
                    GetBoardPriceRequest { id: entry.id() }
                )
                .await
                .unwrap()
                .data,
            entry
        );
        let other = Kit::new();
        assert!(matches!(
            GetBoardPriceUseCase::new(other.repositories.clone(), other.ports.clone())
                .handle(&other.owner(), GetBoardPriceRequest { id: entry.id() })
                .await,
            Err(UseCaseError::NotFound("board_price"))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&[]), GetBoardPriceRequest { id: entry.id() })
                .await,
            Err(UseCaseError::Forbidden("board_price:read"))
        ));
    }
}
