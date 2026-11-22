use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::BoardPriceRepository;
use crate::enterprise::entities::BoardPrice;

pub(crate) struct GetBoardPriceRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetBoardPriceResponse {
    pub(crate) data: BoardPrice,
}

pub(crate) struct GetBoardPriceUseCase {
    board_price_repository: Arc<dyn BoardPriceRepository>,
}

impl GetBoardPriceUseCase {
    pub(crate) fn new(board_price_repository: Arc<dyn BoardPriceRepository>) -> Self {
        Self {
            board_price_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetBoardPriceRequest,
    ) -> Result<GetBoardPriceResponse, UseCaseError> {
        actor.require("board_price:read")?;

        let data = self
            .board_price_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("board_price"))?;

        Ok(GetBoardPriceResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{is_not_found, owner};

    #[tokio::test]
    async fn an_unknown_entry_is_not_found() {
        let result = GetBoardPriceUseCase::new(FakeFinance::new())
            .handle(
                &owner(Uuid::now_v7()),
                GetBoardPriceRequest { id: Uuid::now_v7() },
            )
            .await;
        assert!(is_not_found(&result));
    }
}
