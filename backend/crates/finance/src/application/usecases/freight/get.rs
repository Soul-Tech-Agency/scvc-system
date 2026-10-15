use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::label_ids;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};
use crate::enterprise::entities::freight::Freight;

pub struct GetFreightRequest {
    pub id: Uuid,
}

pub struct GetFreightResponse {
    pub data: Freight,
    pub labels: Labels,
}

pub struct GetFreightUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetFreightUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetFreightRequest,
    ) -> Result<GetFreightResponse, UseCaseError> {
        actor.require("freight:read")?;

        let freight = self
            .repositories
            .freights
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("freight"))?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&freight)),
        )
        .await?;

        Ok(GetFreightResponse {
            data: freight,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    #[tokio::test]
    async fn gets_a_freight_of_the_company_and_reading_needs_permission() {
        let kit = Kit::new();
        let freight = kit.freight(false);
        let usecase = GetFreightUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let response = usecase
            .handle(
                &kit.member(&["freight:read"]),
                GetFreightRequest { id: freight.id() },
            )
            .await
            .unwrap();
        assert_eq!(
            response.labels.partner(kit.carrier),
            Some("Transportes Rápidos")
        );

        let other = Kit::new();
        assert!(matches!(
            GetFreightUseCase::new(other.repositories.clone(), other.ports.clone())
                .handle(&other.owner(), GetFreightRequest { id: freight.id() })
                .await,
            Err(UseCaseError::NotFound("freight"))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&[]), GetFreightRequest { id: freight.id() })
                .await,
            Err(UseCaseError::Forbidden("freight:read"))
        ));
    }
}
