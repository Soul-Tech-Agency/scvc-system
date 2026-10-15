use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::label_ids;
use crate::application::repositories::traits::board_price_repository::{BoardPriceFilter, Day};
use crate::application::usecases::{Labels, Ports, Repositories, invalid, load_labels, page};
use crate::enterprise::entities::board_price::BoardPrice;
use crate::enterprise::value_objects::calendar::{end_of, start_of};

pub struct ListBoardPricesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub product_id: Option<Uuid>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub in_effect_at: Option<DateTime<Utc>>,
    pub in_effect_on: Option<NaiveDate>,
}

pub struct ListBoardPricesResponse {
    pub data: Vec<BoardPrice>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListBoardPricesUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListBoardPricesUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListBoardPricesRequest,
    ) -> Result<ListBoardPricesResponse, UseCaseError> {
        actor.require("board_price:read")?;
        let page = page(request.page, request.per_page)?;
        if let (Some(from), Some(to)) = (request.from, request.to)
            && to < from
        {
            return Err(invalid(
                "to",
                "O fim do período deve ser igual ou posterior ao início.",
            ));
        }
        let filter = BoardPriceFilter {
            product_id: request.product_id,
            from: request.from,
            to: request.to,
            in_effect_at: request.in_effect_at,
            in_effect_on: request.in_effect_on.map(|date| Day {
                starts_at: start_of(date),
                ends_at: end_of(date),
            }),
        };

        let entries = self
            .repositories
            .board_prices
            .list(actor.company_id(), &filter, &page)
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(entries.items.iter()),
        )
        .await?;

        Ok(ListBoardPricesResponse {
            meta: PageMeta::new(&page, entries.total),
            data: entries.items,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, moment};

    fn request() -> ListBoardPricesRequest {
        ListBoardPricesRequest {
            page: None,
            per_page: None,
            product_id: None,
            from: None,
            to: None,
            in_effect_at: None,
            in_effect_on: None,
        }
    }

    fn ids(response: &ListBoardPricesResponse) -> Vec<Uuid> {
        response.data.iter().map(BoardPrice::id).collect()
    }

    #[tokio::test]
    async fn lists_the_latest_first_and_the_one_in_effect_at_a_moment() {
        let kit = Kit::new();
        let yesterday = kit.board_price(kit.soybean.id, "2026-03-09T12:00:00Z", 11_900);
        let morning = kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
        let afternoon = kit.board_price(kit.soybean.id, "2026-03-10T17:00:00Z", 12_150);
        let corn = kit.board_price(kit.corn.id, "2026-03-01T12:00:00Z", 5_900);
        let usecase = ListBoardPricesUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let all = usecase
            .handle(&kit.member(&["board_price:read"]), request())
            .await
            .unwrap();
        let at_noon = usecase
            .handle(
                &kit.owner(),
                ListBoardPricesRequest {
                    in_effect_at: Some(moment("2026-03-10T15:00:00Z")),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(
            ids(&all),
            [afternoon.id(), morning.id(), yesterday.id(), corn.id()]
        );
        assert_eq!(ids(&at_noon), [morning.id(), corn.id()]);
    }

    #[tokio::test]
    async fn lists_the_entries_in_effect_on_a_day() {
        let kit = Kit::new();
        let before = kit.board_price(kit.soybean.id, "2026-03-08T12:00:00Z", 11_800);
        let yesterday = kit.board_price(kit.soybean.id, "2026-03-09T12:00:00Z", 11_900);
        let morning = kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
        kit.board_price(kit.soybean.id, "2026-03-11T11:00:00Z", 12_300);

        let day = ListBoardPricesUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                ListBoardPricesRequest {
                    product_id: Some(kit.soybean.id),
                    in_effect_on: Some(date("2026-03-10")),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(ids(&day), [morning.id(), yesterday.id()]);
        assert!(!ids(&day).contains(&before.id()));
    }

    #[tokio::test]
    async fn requires_board_price_read() {
        let kit = Kit::new();

        assert!(matches!(
            ListBoardPricesUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&[]), request())
                .await,
            Err(UseCaseError::Forbidden("board_price:read"))
        ));
    }
}
