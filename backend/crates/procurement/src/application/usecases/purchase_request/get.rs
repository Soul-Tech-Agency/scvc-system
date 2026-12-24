use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::{Labels, Ports, Repositories, find_allowed, labels};
use crate::enterprise::entities::purchase_request::PurchaseRequest;

pub struct GetPurchaseRequestRequest {
    pub id: Uuid,
}

pub struct GetPurchaseRequestResponse {
    pub data: PurchaseRequest,
    pub labels: Labels,
}

pub struct GetPurchaseRequestUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetPurchaseRequestUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetPurchaseRequestRequest,
    ) -> Result<GetPurchaseRequestResponse, UseCaseError> {
        let (purchase_request, _) = find_allowed(
            &self.repositories,
            &self.ports,
            actor,
            "purchase_request:read",
            request.id,
        )
        .await?;
        let labels = labels(&self.ports, actor, &[&purchase_request]).await?;
        Ok(GetPurchaseRequestResponse {
            data: purchase_request,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    fn usecase(kit: &Kit) -> GetPurchaseRequestUseCase {
        GetPurchaseRequestUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    #[tokio::test]
    async fn shows_the_request_with_the_names_of_who_chose() {
        let kit = Kit::new();
        let (request, _) = kit.bought();

        let response = usecase(&kit)
            .handle(&kit.owner(), GetPurchaseRequestRequest { id: request.id() })
            .await
            .unwrap();

        assert_eq!(response.data, request);
        assert_eq!(response.labels.user(kit.owner_id), Some("Marco"));
        assert!(response.labels.shows_prices(&response.data));
    }

    #[tokio::test]
    async fn without_quote_read_the_prices_are_hidden() {
        let kit = Kit::new();
        let (request, _) = kit.bought();

        let response = usecase(&kit)
            .handle(
                &kit.member(&["purchase_request:read"]),
                GetPurchaseRequestRequest { id: request.id() },
            )
            .await
            .unwrap();

        assert!(!response.labels.shows_prices(&response.data));
        assert_eq!(response.labels.user(kit.owner_id), None);
    }

    #[tokio::test]
    async fn a_request_of_another_company_is_not_found() {
        let kit = Kit::new();
        let other = Kit::new();
        let request = other.waiting();
        kit.adopt(&other);

        let result = usecase(&kit)
            .handle(&kit.owner(), GetPurchaseRequestRequest { id: request.id() })
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::NotFound("purchase_request"))
        ));
    }

    #[tokio::test]
    async fn needs_purchase_request_read() {
        let kit = Kit::new();
        let request = kit.waiting();

        let result = usecase(&kit)
            .handle(
                &kit.member(&["quote:read"]),
                GetPurchaseRequestRequest { id: request.id() },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("purchase_request:read"))
        ));
    }
}
