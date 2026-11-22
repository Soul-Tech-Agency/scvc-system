use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::InputPurchaseRepository;
use crate::enterprise::entities::InputPurchase;

pub(crate) struct GetInputPurchaseRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetInputPurchaseResponse {
    pub(crate) data: InputPurchase,
}

pub(crate) struct GetInputPurchaseUseCase {
    input_purchase_repository: Arc<dyn InputPurchaseRepository>,
}

impl GetInputPurchaseUseCase {
    pub(crate) fn new(input_purchase_repository: Arc<dyn InputPurchaseRepository>) -> Self {
        Self {
            input_purchase_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetInputPurchaseRequest,
    ) -> Result<GetInputPurchaseResponse, UseCaseError> {
        actor.require("input_purchase:read")?;

        let data = self
            .input_purchase_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("input_purchase"))?;

        Ok(GetInputPurchaseResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{is_not_found, owner};

    #[tokio::test]
    async fn an_unknown_input_purchase_is_not_found() {
        let result = GetInputPurchaseUseCase::new(FakeFinance::new())
            .handle(
                &owner(Uuid::now_v7()),
                GetInputPurchaseRequest { id: Uuid::now_v7() },
            )
            .await;
        assert!(is_not_found(&result));
    }
}
