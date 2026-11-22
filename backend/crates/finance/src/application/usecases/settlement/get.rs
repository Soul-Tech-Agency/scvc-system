use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::SettlementRepository;
use crate::enterprise::entities::Settlement;

pub(crate) struct GetSettlementRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetSettlementResponse {
    pub(crate) data: Settlement,
}

pub(crate) struct GetSettlementUseCase {
    settlement_repository: Arc<dyn SettlementRepository>,
}

impl GetSettlementUseCase {
    pub(crate) fn new(settlement_repository: Arc<dyn SettlementRepository>) -> Self {
        Self {
            settlement_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetSettlementRequest,
    ) -> Result<GetSettlementResponse, UseCaseError> {
        actor.require("settlement:read")?;

        let data = self
            .settlement_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("settlement"))?;

        Ok(GetSettlementResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{is_forbidden, is_not_found, owner, restricted};

    #[tokio::test]
    async fn an_unknown_settlement_is_not_found() {
        let usecase = GetSettlementUseCase::new(FakeFinance::new());
        let company_id = Uuid::now_v7();
        let missing = usecase
            .handle(
                &owner(company_id),
                GetSettlementRequest { id: Uuid::now_v7() },
            )
            .await;
        let forbidden = usecase
            .handle(
                &restricted(company_id, &[]),
                GetSettlementRequest { id: Uuid::now_v7() },
            )
            .await;
        assert!(is_not_found(&missing));
        assert!(is_forbidden(&forbidden));
    }
}
