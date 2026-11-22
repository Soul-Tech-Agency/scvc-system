use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::BoardPriceRepository;
use crate::application::usecases::{accepted, snapshot};
use crate::enterprise::entities::BoardPrice;

pub(crate) struct RemoveBoardPriceRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct RemoveBoardPriceResponse {
    pub(crate) data: BoardPrice,
}

pub(crate) struct RemoveBoardPriceUseCase {
    board_price_repository: Arc<dyn BoardPriceRepository>,
}

impl RemoveBoardPriceUseCase {
    pub(crate) fn new(board_price_repository: Arc<dyn BoardPriceRepository>) -> Self {
        Self {
            board_price_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RemoveBoardPriceRequest,
    ) -> Result<RemoveBoardPriceResponse, UseCaseError> {
        actor.require("board_price:delete")?;

        let board_price = self
            .board_price_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("board_price"))?;

        let action = ActionPerformed::new(
            actor,
            "finance.board_price.remove",
            "board_price",
            board_price.id(),
        )
        .before(snapshot::board_price(&board_price));
        accepted(
            self.board_price_repository
                .remove(&board_price, &action)
                .await?,
        )?;

        Ok(RemoveBoardPriceResponse { data: board_price })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{owner, rule_code};
    use crate::enterprise::entities::SpotPrice;
    use crate::enterprise::entities::purchase::tests::purchase;

    #[tokio::test]
    async fn removes_only_an_entry_nobody_used() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let used = BoardPrice::new(company_id, Uuid::now_v7(), None, 5_900, Utc::now()).unwrap();
        let free = BoardPrice::new(company_id, Uuid::now_v7(), None, 5_900, Utc::now()).unwrap();
        fake.add_board_price(used.clone());
        fake.add_board_price(free.clone());
        let mut bought = purchase(company_id, 1_000);
        bought
            .set_spot_price(Some(SpotPrice::new(used.id(), 5_900, 0).unwrap()))
            .unwrap();
        fake.add_purchase(bought);
        let usecase = RemoveBoardPriceUseCase::new(fake.clone());

        let refused = usecase
            .handle(
                &owner(company_id),
                RemoveBoardPriceRequest { id: used.id() },
            )
            .await;
        let removed = usecase
            .handle(
                &owner(company_id),
                RemoveBoardPriceRequest { id: free.id() },
            )
            .await;

        assert_eq!(rule_code(&refused), Some("board_price_in_use"));
        assert!(removed.is_ok());
    }
}
