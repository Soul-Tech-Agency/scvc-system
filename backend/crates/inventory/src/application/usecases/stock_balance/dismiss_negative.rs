use std::collections::HashSet;
use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};

use crate::application::ports::harvest_closing_directory::HarvestClosingDirectory;
use crate::application::repositories::traits::stock_balance_repository::{
    SeenBalance, StockBalanceRepository,
};

const MAX_BALANCES: usize = 100;

fn invalid(message: &str) -> UseCaseError {
    DomainError::Invalid {
        field: "balances",
        message: message.to_string(),
    }
    .into()
}

pub struct DismissNegativeBalancesRequest {
    pub balances: Vec<SeenBalance>,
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
        let mut seen = request.balances;
        if seen.is_empty() || seen.len() > MAX_BALANCES {
            return Err(invalid("Envie de 1 a 100 saldos."));
        }
        if seen.iter().any(|balance| balance.quantity >= 0) {
            return Err(invalid("Envie só saldos abaixo de zero."));
        }
        let mut keys = HashSet::new();
        seen.retain(|balance| {
            keys.insert((balance.product_id, balance.owner_id, balance.harvest_id))
        });
        let closed = self
            .harvest_closings
            .all_in_force(actor.company_id())
            .await?;
        let action = ActionPerformed::new(
            actor,
            "inventory.negative_balance.dismiss",
            "company",
            actor.company_id(),
        );
        let dismissed = self
            .stock_balance_repository
            .dismiss_negative(actor.company_id(), user_id, &closed, &seen, action)
            .await?;
        Ok(DismissNegativeBalancesResponse { dismissed })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::harvest_closing_directory::FakeHarvestClosingDirectory;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::usecases::fixtures::{integration, member};

    struct World {
        company_id: Uuid,
        open: SeenBalance,
        closed: SeenBalance,
        own_in_closed: SeenBalance,
        balances: Arc<FakeMovementRepository>,
        usecase: DismissNegativeBalancesUseCase,
    }

    fn world() -> World {
        let company_id = Uuid::now_v7();
        let seen = |harvest_id, quantity| SeenBalance {
            product_id: Uuid::now_v7(),
            owner_id: Some(Uuid::now_v7()),
            harvest_id,
            quantity,
        };
        let harvest = Uuid::now_v7();
        let (open, closed) = (seen(None, -10), seen(Some(harvest), -20));
        let own_in_closed = SeenBalance {
            owner_id: None,
            ..seen(Some(harvest), -30)
        };
        let balances = Arc::new([open, closed, own_in_closed].iter().fold(
            FakeMovementRepository::default(),
            |balances, seen| {
                balances.with_balance(
                    (company_id, seen.product_id, seen.owner_id, seen.harvest_id),
                    seen.quantity,
                    0,
                )
            },
        ));
        World {
            company_id,
            open,
            closed,
            own_in_closed,
            balances: balances.clone(),
            usecase: DismissNegativeBalancesUseCase::new(
                balances,
                Arc::new(FakeHarvestClosingDirectory::default().closed(company_id, harvest)),
            ),
        }
    }

    async fn dismiss(
        world: &World,
        actor: &Actor,
        balances: Vec<SeenBalance>,
    ) -> Result<i64, UseCaseError> {
        world
            .usecase
            .handle(actor, DismissNegativeBalancesRequest { balances })
            .await
            .map(|response| response.dismissed)
    }

    #[tokio::test]
    async fn hides_only_what_was_seen_once_and_records_it() {
        let world = world();
        let ana = member(world.company_id, &["stock_balance:read"]);
        let unknown = SeenBalance {
            owner_id: None,
            ..world.open
        };
        let seen = vec![
            world.open,
            world.open,
            world.closed,
            world.own_in_closed,
            unknown,
        ];

        assert_eq!(dismiss(&world, &ana, seen.clone()).await.unwrap(), 2);
        assert_eq!(dismiss(&world, &ana, seen).await.unwrap(), 0);

        let actions = world.balances.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "inventory.negative_balance.dismiss");
        assert_eq!(actions[0].after.as_ref().unwrap()["balances"], 2);
    }

    #[tokio::test]
    async fn refuses_no_balance_too_many_or_one_not_below_zero() {
        let world = world();
        let ana = member(world.company_id, &["stock_balance:read"]);
        let zero = SeenBalance {
            quantity: 0,
            ..world.open
        };

        for balances in [vec![], vec![world.open; 101], vec![world.open, zero]] {
            assert!(matches!(
                dismiss(&world, &ana, balances).await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "balances",
                    ..
                }))
            ));
        }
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
                dismiss(&world, &actor, vec![world.open]).await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
    }
}
