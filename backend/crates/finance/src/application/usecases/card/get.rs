use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::card_repository::CardView;
use crate::application::usecases::Repositories;

pub struct GetCardRequest {
    pub id: Uuid,
}

pub struct GetCardResponse {
    pub data: CardView,
}

pub struct GetCardUseCase {
    repositories: Repositories,
}

impl GetCardUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetCardRequest,
    ) -> Result<GetCardResponse, UseCaseError> {
        actor.require("account:read")?;

        let data = self
            .repositories
            .cards
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("card"))?;

        Ok(GetCardResponse { data })
    }
}
