use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{CommissionView, views};
use crate::application::usecases::{Labels, Ports, Repositories};

pub struct GetCommissionRequest {
    pub id: Uuid,
}

pub struct GetCommissionResponse {
    pub data: CommissionView,
    pub labels: Labels,
}

pub struct GetCommissionUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetCommissionUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetCommissionRequest,
    ) -> Result<GetCommissionResponse, UseCaseError> {
        actor.require("commission:read")?;

        let commission = self
            .repositories
            .commissions
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("commission"))?;
        let (views, labels) = views(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            vec![commission],
        )
        .await?;
        let data = views
            .into_iter()
            .next()
            .ok_or(UseCaseError::NotFound("commission"))?;

        Ok(GetCommissionResponse { data, labels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::commission::scenario::build;
    use crate::application::usecases::fixtures::Kit;

    #[tokio::test]
    async fn gets_a_commission_with_its_brokerage() {
        let kit = Kit::new();
        let scenario = build(&kit).await;
        let id = kit.commissions()[0].id();

        let response = GetCommissionUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), GetCommissionRequest { id })
            .await
            .unwrap();

        assert_eq!(response.data.commission.id(), id);
        assert_eq!(response.data.brokerage.id(), scenario.dated.id());
        assert_eq!(
            response.labels.partner(kit.broker),
            Some("Vinicius Corretor")
        );
    }

    #[tokio::test]
    async fn another_companys_commission_is_not_found_and_reading_needs_permission() {
        let kit = Kit::new();
        build(&kit).await;
        let id = kit.commissions()[0].id();
        let other = Kit::new();
        let usecase = GetCommissionUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(&other.owner(), GetCommissionRequest { id })
                .await,
            Err(UseCaseError::NotFound("commission"))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&["contract:read"]), GetCommissionRequest { id })
                .await,
            Err(UseCaseError::Forbidden("commission:read"))
        ));
    }
}
