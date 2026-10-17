use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::label_ids;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};
use crate::enterprise::entities::sale::Sale;

pub struct GetSaleRequest {
    pub id: Uuid,
}

pub struct GetSaleResponse {
    pub data: Sale,
    pub labels: Labels,
}

pub struct GetSaleUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetSaleUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetSaleRequest,
    ) -> Result<GetSaleResponse, UseCaseError> {
        actor.require("sale:read")?;

        let sale = self
            .repositories
            .sales
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("sale"))?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(actor, std::iter::once(&sale)),
        )
        .await?;

        Ok(GetSaleResponse { data: sale, labels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    #[tokio::test]
    async fn gets_a_sale_of_the_company_with_its_buyer_name() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let usecase = GetSaleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let response = usecase
            .handle(
                &kit.member(&["sale:read"]),
                GetSaleRequest { id: sale.id() },
            )
            .await
            .unwrap();
        assert_eq!(
            response.labels.partner(kit.buyer),
            Some("Cerealista Boa Safra")
        );

        let other = Kit::new();
        assert!(matches!(
            GetSaleUseCase::new(other.repositories.clone(), other.ports.clone())
                .handle(&other.owner(), GetSaleRequest { id: sale.id() })
                .await,
            Err(UseCaseError::NotFound("sale"))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&[]), GetSaleRequest { id: sale.id() })
                .await,
            Err(UseCaseError::Forbidden("sale:read"))
        ));
    }
}
