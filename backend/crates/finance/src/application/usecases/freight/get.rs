use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::FreightRepository;
use crate::enterprise::entities::Freight;

pub(crate) struct GetFreightRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetFreightResponse {
    pub(crate) data: Freight,
}

pub(crate) struct GetFreightUseCase {
    freight_repository: Arc<dyn FreightRepository>,
}

impl GetFreightUseCase {
    pub(crate) fn new(freight_repository: Arc<dyn FreightRepository>) -> Self {
        Self { freight_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetFreightRequest,
    ) -> Result<GetFreightResponse, UseCaseError> {
        actor.require("freight:read")?;

        let data = self
            .freight_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("freight"))?;

        Ok(GetFreightResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{is_not_found, owner};

    #[tokio::test]
    async fn an_unknown_freight_is_not_found() {
        let result = GetFreightUseCase::new(FakeFinance::new())
            .handle(
                &owner(Uuid::now_v7()),
                GetFreightRequest { id: Uuid::now_v7() },
            )
            .await;
        assert!(is_not_found(&result));
    }
}
