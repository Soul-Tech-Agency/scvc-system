use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::label_ids;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};
use crate::enterprise::entities::purchase::Purchase;

pub struct GetPurchaseRequest {
    pub id: Uuid,
}

pub struct GetPurchaseResponse {
    pub data: Purchase,
    pub labels: Labels,
}

pub struct GetPurchaseUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetPurchaseUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetPurchaseRequest,
    ) -> Result<GetPurchaseResponse, UseCaseError> {
        actor.require("purchase:read")?;

        let purchase = self
            .repositories
            .purchases
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("purchase"))?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&purchase)),
        )
        .await?;

        Ok(GetPurchaseResponse {
            data: purchase,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::enterprise::entities::purchase::PurchaseDraft;

    #[tokio::test]
    async fn gets_a_purchase_of_the_company_with_its_names() {
        let kit = Kit::new();
        let purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(10),
            purchased_on: date("2026-03-10"),
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap();
        kit.store
            .seed(|state| state.purchases.push(purchase.clone()));
        let usecase = GetPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let response = usecase
            .handle(
                &kit.member(&["purchase:read"]),
                GetPurchaseRequest { id: purchase.id() },
            )
            .await
            .unwrap();
        assert_eq!(response.labels.partner(kit.producer), Some("João da Silva"));
        assert_eq!(
            response.labels.harvest(kit.harvest.id),
            Some("Soja 2025/26")
        );

        let other = Kit::new();
        assert!(matches!(
            GetPurchaseUseCase::new(other.repositories.clone(), other.ports.clone())
                .handle(&other.owner(), GetPurchaseRequest { id: purchase.id() })
                .await,
            Err(UseCaseError::NotFound("purchase"))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&[]), GetPurchaseRequest { id: purchase.id() })
                .await,
            Err(UseCaseError::Forbidden("purchase:read"))
        ));
    }
}
