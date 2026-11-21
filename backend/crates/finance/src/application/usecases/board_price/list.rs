use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{BoardPriceFilter, BoardPriceRepository};
use crate::enterprise::entities::BoardPrice;

pub(crate) struct ListBoardPricesRequest {
    pub(crate) product_id: Option<Uuid>,
    pub(crate) from: Option<DateTime<Utc>>,
    pub(crate) to: Option<DateTime<Utc>>,
    pub(crate) in_effect_at: Option<DateTime<Utc>>,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListBoardPricesResponse {
    pub(crate) data: Vec<BoardPrice>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListBoardPricesUseCase {
    board_price_repository: Arc<dyn BoardPriceRepository>,
}

impl ListBoardPricesUseCase {
    pub(crate) fn new(board_price_repository: Arc<dyn BoardPriceRepository>) -> Self {
        Self {
            board_price_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListBoardPricesRequest,
    ) -> Result<ListBoardPricesResponse, UseCaseError> {
        actor.require("board_price:read")?;

        let filter = BoardPriceFilter {
            product_id: request.product_id,
            from: request.from,
            to: request.to,
            in_effect_at: request.in_effect_at,
        };
        let page = self
            .board_price_repository
            .list(actor.company_id(), &filter, &request.page)
            .await?;

        Ok(ListBoardPricesResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::at;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::owner;

    #[tokio::test]
    async fn in_effect_at_keeps_one_entry_per_product() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let (corn, soy) = (Uuid::now_v7(), Uuid::now_v7());
        for (product, when) in [
            (corn, "2026-03-10T08:00:00-03:00"),
            (corn, "2026-03-10T14:00:00-03:00"),
            (soy, "2026-03-09T08:00:00-03:00"),
        ] {
            fake.add_board_price(
                BoardPrice::restore(
                    Uuid::now_v7(),
                    company_id,
                    product,
                    at(when),
                    100,
                    Utc::now(),
                )
                .unwrap(),
            );
        }

        let response = ListBoardPricesUseCase::new(fake)
            .handle(
                &owner(company_id),
                ListBoardPricesRequest {
                    product_id: None,
                    from: None,
                    to: None,
                    in_effect_at: Some(at("2026-03-10T12:00:00-03:00")),
                    page: PageRequest::new(None, None).unwrap(),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.meta.total, 2);
        assert!(
            response
                .data
                .iter()
                .any(|b| b.product_id() == corn
                    && b.effective_at() == at("2026-03-10T08:00:00-03:00"))
        );
    }
}
