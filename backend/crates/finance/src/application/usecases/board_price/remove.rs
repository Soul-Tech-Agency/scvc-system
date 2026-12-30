use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::board_price_json;
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::{Repositories, rule};
use crate::enterprise::entities::board_price::BoardPrice;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

pub struct RemoveBoardPriceRequest {
    pub id: Uuid,
}

pub struct RemoveBoardPriceResponse {
    pub data: BoardPrice,
}

pub struct RemoveBoardPriceUseCase {
    repositories: Repositories,
}

impl RemoveBoardPriceUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveBoardPriceRequest,
    ) -> Result<RemoveBoardPriceResponse, UseCaseError> {
        actor.require("board_price:delete")?;

        let entry = self
            .repositories
            .board_prices
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("board_price"))?;
        if self
            .repositories
            .board_prices
            .in_use(actor.company_id(), entry.id())
            .await?
        {
            return Err(rule(
                "board_price_in_use",
                "Esta lousa já foi usada em compras ou vendas e não pode ser apagada.",
            ));
        }

        let action = ActionPerformed::new(
            actor,
            "finance.board_price.remove",
            "board_price",
            entry.id(),
        )
        .before(board_price_json(&entry));
        let mut changes = Changes::audited(action);
        changes.periods.push(PeriodTouch::month(
            entry.company_id(),
            date_of(entry.effective_at()),
        ));
        changes.deleted_board_prices.push(entry.clone());
        self.repositories.unit_of_work.commit(changes).await?;

        Ok(RemoveBoardPriceResponse { data: entry })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft, SpotPrice};

    #[tokio::test]
    async fn a_lousa_of_a_closed_month_is_not_deleted() {
        let kit = Kit::new();
        let entry = kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
        kit.store.close_month(kit.company_id, date("2026-03-01"));

        assert!(matches!(
            RemoveBoardPriceUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), RemoveBoardPriceRequest { id: entry.id() })
                .await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-03-01")
        ));
        assert_eq!(kit.store.state().board_prices, [entry]);
    }

    #[tokio::test]
    async fn deletes_an_entry_nobody_used() {
        let kit = Kit::new();
        let entry = kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);

        RemoveBoardPriceUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["board_price:delete"]),
                RemoveBoardPriceRequest { id: entry.id() },
            )
            .await
            .unwrap();

        assert!(kit.store.state().board_prices.is_empty());
    }

    #[tokio::test]
    async fn an_entry_a_purchase_used_is_kept() {
        let kit = Kit::new();
        let entry = kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
        let mut purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(10),
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id: None,
        })
        .unwrap();
        purchase
            .price_at_spot(SpotPrice::new(entry.id(), 12_000, 0).unwrap())
            .unwrap();
        kit.store.seed(|state| state.purchases.push(purchase));

        assert!(matches!(
            RemoveBoardPriceUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), RemoveBoardPriceRequest { id: entry.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "board_price_in_use",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_board_price_delete() {
        let kit = Kit::new();

        assert!(matches!(
            RemoveBoardPriceUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.member(&["board_price:create"]),
                    RemoveBoardPriceRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("board_price:delete"))
        ));
    }
}
