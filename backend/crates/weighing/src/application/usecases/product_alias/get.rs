use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::labels;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::repositories::traits::product_alias_repository::ProductAliasRepository;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::usecases::AliasLabels;
use crate::enterprise::entities::product_alias::ProductAlias;

pub struct GetProductAliasRequest {
    pub id: Uuid,
}

pub struct GetProductAliasResponse {
    pub data: ProductAlias,
    pub labels: AliasLabels,
}

pub struct GetProductAliasUseCase {
    product_alias_repository: Arc<dyn ProductAliasRepository>,
    scale_repository: Arc<dyn ScaleRepository>,
    product_catalog: Arc<dyn ProductCatalog>,
}

impl GetProductAliasUseCase {
    pub fn new(
        product_alias_repository: Arc<dyn ProductAliasRepository>,
        scale_repository: Arc<dyn ScaleRepository>,
        product_catalog: Arc<dyn ProductCatalog>,
    ) -> Self {
        Self {
            product_alias_repository,
            scale_repository,
            product_catalog,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetProductAliasRequest,
    ) -> Result<GetProductAliasResponse, UseCaseError> {
        actor.require("product_alias:read")?;

        let alias = self
            .product_alias_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("product_alias"))?;
        let labels = labels(
            self.scale_repository.as_ref(),
            self.product_catalog.as_ref(),
            actor.company_id(),
            &[&alias],
        )
        .await?;

        Ok(GetProductAliasResponse {
            data: alias,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};

    fn usecase(world: &World) -> GetProductAliasUseCase {
        GetProductAliasUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.products()),
        )
    }

    #[tokio::test]
    async fn returns_the_alias_with_its_scale_and_product_names() {
        let world = World::new().linked();
        let alias = world.product_alias_of("3");

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &["product_alias:read"]),
                GetProductAliasRequest { id: alias.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.data, alias);
        assert_eq!(response.labels.link_name(world.soybean), Some("Soja"));
        assert_eq!(
            response.labels.scale_name(world.scale.id()),
            Some("Balança da matriz")
        );
    }

    #[tokio::test]
    async fn requires_product_alias_read_in_the_active_company() {
        let world = World::new().linked();
        let alias = world.product_alias_of("3");

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["participant_alias:read"]),
                    GetProductAliasRequest { id: alias.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("product_alias:read"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    GetProductAliasRequest { id: alias.id() }
                )
                .await,
            Err(UseCaseError::NotFound("product_alias"))
        ));
    }
}
