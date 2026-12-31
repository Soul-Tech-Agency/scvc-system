use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{alias_json, labels};
use crate::application::repositories::traits::discount_alias_repository::DiscountAliasRepository;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::usecases::AliasLabels;
use crate::enterprise::entities::discount_alias::DiscountAlias;

pub struct UpdateDiscountAliasRequest {
    pub id: Uuid,
    pub moisture: Option<bool>,
    pub impurity: Option<bool>,
}

pub struct UpdateDiscountAliasResponse {
    pub data: DiscountAlias,
    pub labels: AliasLabels,
}

pub struct UpdateDiscountAliasUseCase {
    discount_alias_repository: Arc<dyn DiscountAliasRepository>,
    scale_repository: Arc<dyn ScaleRepository>,
}

impl UpdateDiscountAliasUseCase {
    pub fn new(
        discount_alias_repository: Arc<dyn DiscountAliasRepository>,
        scale_repository: Arc<dyn ScaleRepository>,
    ) -> Self {
        Self {
            discount_alias_repository,
            scale_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateDiscountAliasRequest,
    ) -> Result<UpdateDiscountAliasResponse, UseCaseError> {
        actor.require("discount_alias:update")?;

        let mut alias = self
            .discount_alias_repository
            .find_scale_alias(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("discount_alias"))?;
        let previous = alias.clone();
        alias.mark(
            request.moisture.unwrap_or(alias.moisture()),
            request.impurity.unwrap_or(alias.impurity()),
        )?;

        if alias != previous {
            let action = ActionPerformed::new(
                actor,
                "weighing.discount_alias.update",
                "discount_alias",
                alias.id(),
            )
            .before(alias_json(&previous))
            .after(alias_json(&alias));
            self.discount_alias_repository.save(&alias, &action).await?;
        }

        let labels = labels(
            self.scale_repository.as_ref(),
            actor.company_id(),
            &[&alias],
        )
        .await?;
        Ok(UpdateDiscountAliasResponse {
            data: alias,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};

    fn usecase(world: &World) -> UpdateDiscountAliasUseCase {
        UpdateDiscountAliasUseCase::new(world.store.clone(), world.store.clone())
    }

    async fn mark(
        world: &World,
        alias: &DiscountAlias,
        moisture: Option<bool>,
        impurity: Option<bool>,
    ) -> Result<UpdateDiscountAliasResponse, UseCaseError> {
        usecase(world)
            .handle(
                &member(world.company_id, &["discount_alias:update"]),
                UpdateDiscountAliasRequest {
                    id: alias.id(),
                    moisture,
                    impurity,
                },
            )
            .await
    }

    #[tokio::test]
    async fn marks_a_code_as_moisture_and_unmarks_it_with_an_audit_record() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.store.discount_aliases()[0].clone();

        let marked = mark(&world, &alias, Some(true), None).await.unwrap();
        let unmarked = mark(&world, &alias, Some(false), None).await.unwrap();

        assert!(marked.data.moisture());
        assert_eq!(
            marked.labels.scale_name(world.scale.id()),
            Some("Balança da matriz")
        );
        assert!(!unmarked.data.moisture());
        assert!(!world.store.discount_aliases()[0].moisture());
        let actions: Vec<_> = world
            .store
            .actions()
            .into_iter()
            .filter(|action| action.action == "weighing.discount_alias.update")
            .collect();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].before.as_ref().unwrap()["moisture"], false);
        assert_eq!(actions[0].after.as_ref().unwrap()["moisture"], true);
    }

    #[tokio::test]
    async fn marks_a_code_as_impurity_and_never_together_with_moisture() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.store.discount_aliases()[0].clone();

        let marked = mark(&world, &alias, None, Some(true)).await.unwrap();
        let before = world.store.actions().len();
        let refused = mark(&world, &alias, Some(true), None).await;
        assert_eq!(world.store.actions().len(), before);
        let swapped = mark(&world, &alias, Some(true), Some(false)).await.unwrap();

        assert!(marked.data.impurity() && !marked.data.moisture());
        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "discount_mark_conflict",
                ..
            }))
        ));
        assert!(swapped.data.moisture() && !swapped.data.impurity());
        let after = world.store.actions().last().unwrap().after.clone().unwrap();
        assert_eq!(after["moisture"], true);
        assert_eq!(after["impurity"], false);
    }

    #[tokio::test]
    async fn an_absent_or_unchanged_mark_writes_nothing() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.store.discount_aliases()[0].clone();
        let before = world.store.actions().len();

        mark(&world, &alias, None, None).await.unwrap();
        mark(&world, &alias, Some(false), None).await.unwrap();

        assert_eq!(world.store.actions().len(), before);
    }

    #[tokio::test]
    async fn requires_discount_alias_update_in_the_active_company() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.store.discount_aliases()[0].clone();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["discount_alias:read"]),
                    UpdateDiscountAliasRequest {
                        id: alias.id(),
                        moisture: Some(true),
                        impurity: None
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("discount_alias:update"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    UpdateDiscountAliasRequest {
                        id: alias.id(),
                        moisture: Some(true),
                        impurity: None
                    }
                )
                .await,
            Err(UseCaseError::NotFound("discount_alias"))
        ));
    }
}
