use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{alias_json, labels};
use crate::application::repositories::traits::discount_alias_repository::DiscountAliasRepository;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::usecases::AliasLabels;
use crate::enterprise::entities::discount_alias::DiscountAlias;
use crate::enterprise::value_objects::discount_values::discount_unit;

pub struct UpdateDiscountAliasRequest {
    pub id: Uuid,
    pub moisture: Option<bool>,
    pub unit: Option<Option<String>>,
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
        if request.unit.is_some() && actor.user_id().is_none() {
            return Err(UseCaseError::Forbidden("user"));
        }
        let unit = request
            .unit
            .as_ref()
            .map(|unit| discount_unit(unit.as_deref()))
            .transpose()?;

        let mut alias = self
            .discount_alias_repository
            .find_scale_alias(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("discount_alias"))?;
        let previous = alias.clone();
        if let Some(moisture) = request.moisture {
            alias.mark_moisture(moisture);
        }
        if let Some(unit) = &unit {
            alias.change_unit(unit.as_deref())?;
        }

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
    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};

    fn usecase(world: &World) -> UpdateDiscountAliasUseCase {
        UpdateDiscountAliasUseCase::new(world.store.clone(), world.store.clone())
    }

    async fn mark(
        world: &World,
        alias: &DiscountAlias,
        moisture: Option<bool>,
    ) -> Result<UpdateDiscountAliasResponse, UseCaseError> {
        usecase(world)
            .handle(
                &member(world.company_id, &["discount_alias:update"]),
                UpdateDiscountAliasRequest {
                    id: alias.id(),
                    moisture,
                    unit: None,
                },
            )
            .await
    }

    #[tokio::test]
    async fn marks_a_code_as_moisture_and_unmarks_it_with_an_audit_record() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.store.discount_aliases()[0].clone();

        let marked = mark(&world, &alias, Some(true)).await.unwrap();
        let unmarked = mark(&world, &alias, Some(false)).await.unwrap();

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
    async fn an_absent_or_unchanged_mark_writes_nothing() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.store.discount_aliases()[0].clone();
        let before = world.store.actions().len();

        mark(&world, &alias, None).await.unwrap();
        mark(&world, &alias, Some(false)).await.unwrap();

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
                        unit: None,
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
                        unit: None,
                    }
                )
                .await,
            Err(UseCaseError::NotFound("discount_alias"))
        ));
    }
}
