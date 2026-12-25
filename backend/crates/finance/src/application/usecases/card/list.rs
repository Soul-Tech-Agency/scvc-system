use shared_kernel::{Actor, PageMeta, UseCaseError};

use crate::application::repositories::traits::card_repository::CardView;
use crate::application::usecases::{Repositories, page};

pub struct ListCardsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListCardsResponse {
    pub data: Vec<CardView>,
    pub meta: PageMeta,
}

pub struct ListCardsUseCase {
    repositories: Repositories,
}

impl ListCardsUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListCardsRequest,
    ) -> Result<ListCardsResponse, UseCaseError> {
        actor.require("account:read")?;
        let page = page(request.page, request.per_page)?;

        let cards = self
            .repositories
            .cards
            .list(actor.company_id(), &page)
            .await?;

        Ok(ListCardsResponse {
            meta: PageMeta::new(&page, cards.total),
            data: cards.items,
        })
    }
}
