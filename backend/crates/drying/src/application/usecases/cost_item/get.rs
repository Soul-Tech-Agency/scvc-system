use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::repositories::traits::DryingCostItemRepository;
use crate::application::usecases::category_names;
use crate::enterprise::entities::drying_cost_items::DryingCostItems;

pub struct DryingCostItemsResponse {
    pub data: DryingCostItems,
    pub category_names: HashMap<Uuid, String>,
}

pub struct GetDryingCostItemsUseCase {
    drying_cost_item_repository: Arc<dyn DryingCostItemRepository>,
    finance_directory: Arc<dyn FinanceDirectory>,
}

impl GetDryingCostItemsUseCase {
    pub fn new(
        drying_cost_item_repository: Arc<dyn DryingCostItemRepository>,
        finance_directory: Arc<dyn FinanceDirectory>,
    ) -> Self {
        Self {
            drying_cost_item_repository,
            finance_directory,
        }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<DryingCostItemsResponse, UseCaseError> {
        actor.require("drying_cost:read")?;

        let items = self
            .drying_cost_item_repository
            .find(actor.company_id())
            .await?;
        let category_names = category_names(
            self.finance_directory.as_ref(),
            actor.company_id(),
            &items.category_ids(),
        )
        .await?;
        Ok(DryingCostItemsResponse {
            data: items,
            category_names,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, member};

    #[tokio::test]
    async fn answers_the_list_in_order_with_names_and_none_for_a_category_finance_no_longer_finds()
    {
        let world = World::new();
        let removed = Uuid::now_v7();
        world
            .store
            .replace_for_test(world.company_id, &[(world.energia, 80), (removed, 100)]);

        let response = GetDryingCostItemsUseCase::new(world.store.clone(), world.finance.clone())
            .handle(&member(world.company_id, &["drying_cost:read"]))
            .await
            .unwrap();

        assert_eq!(response.data.category_ids(), [world.energia, removed]);
        assert_eq!(
            response
                .category_names
                .get(&world.energia)
                .map(String::as_str),
            Some("Energia")
        );
        assert_eq!(response.category_names.get(&removed), None);
    }

    #[tokio::test]
    async fn requires_drying_cost_read() {
        let world = World::new();

        assert!(matches!(
            GetDryingCostItemsUseCase::new(world.store.clone(), world.finance.clone())
                .handle(&member(world.company_id, &["drying_cost:update"]))
                .await,
            Err(UseCaseError::Forbidden("drying_cost:read"))
        ));
    }
}
