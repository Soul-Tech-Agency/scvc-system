use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::get::DryingCostItemsResponse;
use super::items_json;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::repositories::traits::DryingCostItemRepository;
use crate::enterprise::entities::drying_cost_items::DryingCostItems;

pub struct UpdateDryingCostItemsRequest {
    pub items: Vec<(Uuid, i32)>,
}

pub struct UpdateDryingCostItemsUseCase {
    drying_cost_item_repository: Arc<dyn DryingCostItemRepository>,
    finance_directory: Arc<dyn FinanceDirectory>,
}

impl UpdateDryingCostItemsUseCase {
    pub fn new(
        drying_cost_item_repository: Arc<dyn DryingCostItemRepository>,
        finance_directory: Arc<dyn FinanceDirectory>,
    ) -> Self {
        Self {
            drying_cost_item_repository,
            finance_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateDryingCostItemsRequest,
    ) -> Result<DryingCostItemsResponse, UseCaseError> {
        actor.require("drying_cost:update")?;
        let company_id = actor.company_id();
        let items = DryingCostItems::new(company_id, &request.items)?;

        let current = self.drying_cost_item_repository.find(company_id).await?;
        let categories = if items.items().is_empty() {
            Vec::new()
        } else {
            self.finance_directory
                .categories(company_id, &items.category_ids())
                .await?
        };
        for (index, item) in items.items().iter().enumerate() {
            if current.contains(item.category_id) {
                continue;
            }
            let category = categories
                .iter()
                .find(|category| category.id == item.category_id)
                .ok_or(UseCaseError::NotFound("category"))?;
            if category.kind != "expense" {
                return Err(DryingCostItems::not_an_expense(index).into());
            }
        }

        if items.items() != current.items() {
            let action = ActionPerformed::new(
                actor,
                "drying.cost_items.update",
                "drying_cost_items",
                company_id,
            )
            .before(items_json(&current))
            .after(items_json(&items));
            self.drying_cost_item_repository
                .replace(&items, &action)
                .await?;
        }

        Ok(DryingCostItemsResponse {
            category_names: categories
                .into_iter()
                .map(|category| (category.id, category.name))
                .collect(),
            data: items,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};

    fn usecase(world: &World) -> UpdateDryingCostItemsUseCase {
        UpdateDryingCostItemsUseCase::new(world.store.clone(), world.finance.clone())
    }

    async fn save(
        world: &World,
        items: &[(Uuid, i32)],
    ) -> Result<DryingCostItemsResponse, UseCaseError> {
        usecase(world)
            .handle(
                &member(world.company_id, &["drying_cost:update"]),
                UpdateDryingCostItemsRequest {
                    items: items.to_vec(),
                },
            )
            .await
    }

    fn invalid(result: Result<DryingCostItemsResponse, UseCaseError>) -> (&'static str, String) {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => (field, message),
            Err(other) => panic!("expected invalid, got {other:?}"),
            Ok(_) => panic!("expected invalid, got Ok"),
        }
    }

    #[tokio::test]
    async fn keeps_the_list_in_order_with_names_and_audits_it() {
        let world = World::new();
        let list = [
            (world.lenha, 100),
            (world.energia, 80),
            (world.agua, 100),
            (world.salarios, 100),
        ];

        let response = save(&world, &list).await.unwrap();

        assert_eq!(
            response.data.category_ids(),
            [world.lenha, world.energia, world.agua, world.salarios]
        );
        assert_eq!(response.data.items()[1].share, 80);
        assert_eq!(
            response
                .category_names
                .get(&world.lenha)
                .map(String::as_str),
            Some("Lenha")
        );
        assert_eq!(
            world.store.cost_items(world.company_id).unwrap(),
            response.data
        );
        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "drying.cost_items.update");
        assert_eq!(actions[0].entity_id, world.company_id);
        assert_eq!(
            actions[0].before.as_ref().unwrap()["items"],
            serde_json::json!([])
        );
        assert_eq!(
            actions[0].after.as_ref().unwrap()["items"][1],
            serde_json::json!({ "category_id": world.energia, "share": 80 })
        );
        assert!(actions[0].personal_fields.is_empty());
    }

    #[tokio::test]
    async fn the_same_list_writes_nothing_and_an_empty_list_clears_it() {
        let world = World::new();
        save(&world, &[(world.lenha, 100)]).await.unwrap();

        save(&world, &[(world.lenha, 100)]).await.unwrap();
        assert_eq!(world.store.actions().len(), 1);

        let cleared = save(&world, &[]).await.unwrap();
        assert!(cleared.data.items().is_empty());
        assert!(
            world
                .store
                .cost_items(world.company_id)
                .unwrap()
                .items()
                .is_empty()
        );
        assert_eq!(world.store.actions().len(), 2);
    }

    #[tokio::test]
    async fn refuses_a_bad_share_an_income_category_and_a_category_twice() {
        let world = World::new();

        assert_eq!(
            invalid(save(&world, &[(world.lenha, 100), (world.energia, 0)]).await),
            (
                "items.1.share",
                "Informe um percentual entre 1 e 100.".to_string()
            )
        );
        assert_eq!(
            invalid(save(&world, &[(world.lenha, 101)]).await).0,
            "items.0.share"
        );
        assert_eq!(
            invalid(save(&world, &[(world.lenha, 100), (world.venda, 10)]).await),
            (
                "items.1.category_id",
                "Só categorias de despesa entram no custo da secagem.".to_string()
            )
        );
        assert_eq!(
            invalid(save(&world, &[(world.lenha, 100), (world.lenha, 50)]).await),
            (
                "items.1.category_id",
                "Esta categoria já está no custo.".to_string()
            )
        );
        assert!(world.store.cost_items(world.company_id).is_none());
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_category_not_in_finance_is_not_found_unless_it_is_already_in_the_list() {
        let world = World::new();
        let removed = Uuid::now_v7();

        assert!(matches!(
            save(&world, &[(removed, 100)]).await,
            Err(UseCaseError::NotFound("category"))
        ));

        world
            .store
            .replace_for_test(world.company_id, &[(removed, 100)]);
        let response = save(&world, &[(removed, 50), (world.lenha, 100)])
            .await
            .unwrap();
        assert_eq!(response.data.items()[0].share, 50);
        assert_eq!(response.category_names.get(&removed), None);
    }

    #[tokio::test]
    async fn requires_drying_cost_update_and_keeps_companies_apart() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["drying_cost:read"]),
                    UpdateDryingCostItemsRequest { items: Vec::new() }
                )
                .await,
            Err(UseCaseError::Forbidden("drying_cost:update"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    UpdateDryingCostItemsRequest {
                        items: vec![(world.lenha, 100)]
                    }
                )
                .await,
            Err(UseCaseError::NotFound("category"))
        ));
    }
}
