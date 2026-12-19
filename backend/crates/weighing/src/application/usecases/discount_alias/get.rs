use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::labels;
use crate::application::repositories::traits::discount_alias_repository::DiscountAliasRepository;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::usecases::AliasLabels;
use crate::enterprise::entities::discount_alias::DiscountAlias;

pub struct GetDiscountAliasRequest {
    pub id: Uuid,
}

pub struct GetDiscountAliasResponse {
    pub data: DiscountAlias,
    pub labels: AliasLabels,
}

pub struct GetDiscountAliasUseCase {
    discount_alias_repository: Arc<dyn DiscountAliasRepository>,
    scale_repository: Arc<dyn ScaleRepository>,
}

impl GetDiscountAliasUseCase {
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
        request: GetDiscountAliasRequest,
    ) -> Result<GetDiscountAliasResponse, UseCaseError> {
        actor.require("discount_alias:read")?;

        let alias = self
            .discount_alias_repository
            .find_scale_alias(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("discount_alias"))?;
        let labels = labels(
            self.scale_repository.as_ref(),
            actor.company_id(),
            &[&alias],
        )
        .await?;

        Ok(GetDiscountAliasResponse {
            data: alias,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};

    fn usecase(world: &World) -> GetDiscountAliasUseCase {
        GetDiscountAliasUseCase::new(world.store.clone(), world.store.clone())
    }

    #[tokio::test]
    async fn returns_the_discount_kind_with_its_scale_name() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.store.discount_aliases()[0].clone();

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &["discount_alias:read"]),
                GetDiscountAliasRequest { id: alias.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.data.name(), Some("Umidade"));
        assert_eq!(
            response.labels.scale_name(world.scale.id()),
            Some("Balança da matriz")
        );
    }

    #[tokio::test]
    async fn requires_discount_alias_read_in_the_active_company() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let alias = world.store.discount_aliases()[0].clone();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["ticket:read"]),
                    GetDiscountAliasRequest { id: alias.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("discount_alias:read"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    GetDiscountAliasRequest { id: alias.id() }
                )
                .await,
            Err(UseCaseError::NotFound("discount_alias"))
        ));
    }
}
