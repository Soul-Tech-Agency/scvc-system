use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::credit_card_repository::NamedBill;
use crate::application::usecases::{Repositories, page};
use crate::enterprise::value_objects::card_kind::CardKind;

pub struct ListCardBillsRequest {
    pub card_id: Uuid,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListCardBillsResponse {
    pub data: Vec<NamedBill>,
    pub meta: PageMeta,
}

pub struct ListCardBillsUseCase {
    repositories: Repositories,
}

impl ListCardBillsUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    /// Latest first. The whole card is read: its credit runs from its first bill, and a card
    /// gains one bill a month.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListCardBillsRequest,
    ) -> Result<ListCardBillsResponse, UseCaseError> {
        actor.require("title:read")?;
        let page = page(request.page, request.per_page)?;
        let company_id = actor.company_id();
        let card = self
            .repositories
            .cards
            .find(company_id, request.card_id)
            .await?
            .filter(|view| view.card.kind() == CardKind::Credit)
            .ok_or(UseCaseError::NotFound("card"))?
            .card;
        let figures = self
            .repositories
            .credit_cards
            .figures(company_id, card.id())
            .await?;

        Ok(ListCardBillsResponse {
            meta: PageMeta::new(&page, i64::try_from(figures.len()).unwrap_or(i64::MAX)),
            data: figures
                .into_iter()
                .rev()
                .skip(usize::try_from(page.offset()).unwrap_or(usize::MAX))
                .take(usize::try_from(page.limit()).unwrap_or(usize::MAX))
                .map(|figures| NamedBill {
                    figures,
                    card_name: card.name().to_string(),
                })
                .collect(),
        })
    }
}
