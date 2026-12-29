use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use crate::application::ports::harvest_closing_directory::HarvestClosingDirectory;
use crate::application::repositories::traits::stock_balance_repository::StockBalanceRepository;

pub struct DismissNegativeBalancesRequest {
    pub expected_total: i64,
}

pub struct DismissNegativeBalancesResponse {
    pub dismissed: i64,
}

pub struct DismissNegativeBalancesUseCase {
    stock_balance_repository: Arc<dyn StockBalanceRepository>,
    harvest_closings: Arc<dyn HarvestClosingDirectory>,
}

impl DismissNegativeBalancesUseCase {
    pub fn new(
        stock_balance_repository: Arc<dyn StockBalanceRepository>,
        harvest_closings: Arc<dyn HarvestClosingDirectory>,
    ) -> Self {
        Self {
            stock_balance_repository,
            harvest_closings,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DismissNegativeBalancesRequest,
    ) -> Result<DismissNegativeBalancesResponse, UseCaseError> {
        let user_id = actor.caller().require_user()?;
        if actor.caller().assistant_connection_id().is_some() {
            return Err(UseCaseError::Forbidden("user"));
        }
        actor.require("stock_balance:read")?;
        let closed = self
            .harvest_closings
            .all_in_force(actor.company_id())
            .await?;
        let action = ActionPerformed::new(
            actor,
            "inventory.negative_balance.dismiss",
            "company",
            actor.company_id(),
        )
        .after(json!({ "balances": request.expected_total }));
        let dismissed = self
            .stock_balance_repository
            .dismiss_negative(
                actor.company_id(),
                user_id,
                &closed,
                request.expected_total,
                &action,
            )
            .await?;
        Ok(DismissNegativeBalancesResponse { dismissed })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::RepositoryError;
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::harvest_closing_directory::FakeHarvestClosingDirectory;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::usecases::fixtures::{integration, member};

    struct World {
        company_id: Uuid,
        balances: Arc<FakeMovementRepository>,
        usecase: DismissNegativeBalancesUseCase,
    }

    fn world() -> World {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let closed = Uuid::now_v7();
        let owner = || Some(Uuid::now_v7());
        let balances = Arc::new(
            FakeMovementRepository::default()
                .with_balance((company_id, product_id, owner(), None), -1, 0)
                .with_balance((company_id, product_id, owner(), None), -2, 0)
                .with_balance((company_id, product_id, owner(), Some(closed)), -3, 0)
                .with_balance((company_id, product_id, owner(), None), 4, 0)
                .with_balance((Uuid::now_v7(), product_id, owner(), None), -5, 0),
        );
        World {
            company_id,
            balances: balances.clone(),
            usecase: DismissNegativeBalancesUseCase::new(
                balances,
                Arc::new(FakeHarvestClosingDirectory::default().closed(company_id, closed)),
            ),
        }
    }

    async fn dismiss(
        world: &World,
        actor: &Actor,
        expected_total: i64,
    ) -> Result<i64, UseCaseError> {
        world
            .usecase
            .handle(actor, DismissNegativeBalancesRequest { expected_total })
            .await
            .map(|response| response.dismissed)
    }

    #[tokio::test]
    async fn hides_what_the_notice_counted_once_and_records_it() {
        let world = world();
        let ana = member(world.company_id, &["stock_balance:read"]);

        assert_eq!(dismiss(&world, &ana, 2).await.unwrap(), 2);
        assert_eq!(dismiss(&world, &ana, 2).await.unwrap(), 0);

        let actions = world.balances.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "inventory.negative_balance.dismiss");
    }

    #[tokio::test]
    async fn refuses_a_count_the_person_did_not_see() {
        let world = world();
        let ana = member(world.company_id, &["stock_balance:read"]);

        assert!(matches!(
            dismiss(&world, &ana, 1).await,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert!(world.balances.actions().is_empty());
    }

    #[tokio::test]
    async fn only_a_person_who_reads_the_balances_dismisses_them() {
        let world = world();
        let reader = member(world.company_id, &["stock_balance:read"]);

        for actor in [
            member(world.company_id, &["movement:read"]),
            integration(world.company_id, &["stock_balance:read"]),
            reader.with_assistant_connection(Uuid::now_v7()),
        ] {
            assert!(matches!(
                dismiss(&world, &actor, 2).await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
    }
}
