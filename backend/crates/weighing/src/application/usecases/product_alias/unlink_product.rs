use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::product_alias_repository::ProductAliasRepository;
use crate::application::usecases::require_system;

pub struct UnlinkPurgedProductRequest {
    pub product_id: Uuid,
    pub inbox: InboxEntry,
}

pub struct UnlinkPurgedProductResponse {
    pub data: Option<i64>,
}

pub struct UnlinkPurgedProductUseCase {
    product_alias_repository: Arc<dyn ProductAliasRepository>,
}

impl UnlinkPurgedProductUseCase {
    pub fn new(product_alias_repository: Arc<dyn ProductAliasRepository>) -> Self {
        Self {
            product_alias_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UnlinkPurgedProductRequest,
    ) -> Result<UnlinkPurgedProductResponse, UseCaseError> {
        require_system(actor)?;

        let linked = self
            .product_alias_repository
            .count_linked(actor.company_id(), request.product_id)
            .await?;
        if linked == 0 {
            self.product_alias_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(UnlinkPurgedProductResponse { data: None });
        }

        let action = ActionPerformed::new(
            actor,
            "weighing.product_purged",
            "product",
            request.product_id,
        )
        .after(json!({ "product_aliases": linked }));
        let unlinked = self
            .product_alias_repository
            .unlink_product(
                actor.company_id(),
                request.product_id,
                &action,
                &request.inbox,
            )
            .await?;

        Ok(UnlinkPurgedProductResponse {
            data: unlinked.then_some(linked),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, inbox, owner, system};

    fn usecase(world: &World) -> UnlinkPurgedProductUseCase {
        UnlinkPurgedProductUseCase::new(world.store.clone())
    }

    #[tokio::test]
    async fn unlinks_every_alias_of_the_purged_product_once() {
        let world = World::new().linked();
        let entry = inbox("weighing.ProductPurged");
        let request = || UnlinkPurgedProductRequest {
            product_id: world.soybean,
            inbox: entry,
        };

        let first = usecase(&world)
            .handle(&system(world.company_id), request())
            .await
            .unwrap();
        let again = usecase(&world)
            .handle(&system(world.company_id), request())
            .await
            .unwrap();

        assert_eq!(first.data, Some(1));
        assert_eq!(again.data, None);
        assert_eq!(world.product_alias_of("3").product_id(), None);
        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "weighing.product_purged");
    }

    #[tokio::test]
    async fn a_product_of_another_company_unlinks_nothing() {
        let world = World::new().linked();

        usecase(&world)
            .handle(
                &system(Uuid::now_v7()),
                UnlinkPurgedProductRequest {
                    product_id: world.soybean,
                    inbox: inbox("weighing.ProductPurged"),
                },
            )
            .await
            .unwrap();

        assert_eq!(
            world.product_alias_of("3").product_id(),
            Some(world.soybean)
        );
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let world = World::new().linked();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(world.company_id),
                    UnlinkPurgedProductRequest {
                        product_id: world.soybean,
                        inbox: inbox("weighing.ProductPurged"),
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
