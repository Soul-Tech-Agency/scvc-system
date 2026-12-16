use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::require_read;
use crate::application::repositories::traits::manual_discount_kind_repository::{
    ManualDiscountKindRepository, ManualDiscountKindView,
};

pub struct GetManualDiscountKindRequest {
    pub id: Uuid,
}

pub struct GetManualDiscountKindResponse {
    pub data: ManualDiscountKindView,
}

pub struct GetManualDiscountKindUseCase {
    kind_repository: Arc<dyn ManualDiscountKindRepository>,
}

impl GetManualDiscountKindUseCase {
    pub fn new(kind_repository: Arc<dyn ManualDiscountKindRepository>) -> Self {
        Self { kind_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetManualDiscountKindRequest,
    ) -> Result<GetManualDiscountKindResponse, UseCaseError> {
        require_read(actor)?;
        let data = self
            .kind_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("manual_discount_kind"))?;
        Ok(GetManualDiscountKindResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, integration, member, owner};
    use crate::application::usecases::manual_discount_kind::test_kind;

    async fn get(
        world: &World,
        actor: &Actor,
        id: Uuid,
    ) -> Result<GetManualDiscountKindResponse, UseCaseError> {
        GetManualDiscountKindUseCase::new(world.store.clone())
            .handle(actor, GetManualDiscountKindRequest { id })
            .await
    }

    #[tokio::test]
    async fn whoever_types_or_reads_tickets_gets_a_kind() {
        let world = World::new();
        let kind = test_kind(&world.store, &owner(world.company_id), "Umidade", true).await;

        for granted in ["manual_ticket:create", "ticket:read", "discount_alias:read"] {
            let found = get(&world, &member(world.company_id, &[granted]), kind.id())
                .await
                .unwrap();
            assert_eq!(found.data.kind, kind);
            assert!(!found.data.in_use);
        }
        assert!(matches!(
            get(
                &world,
                &integration(world.company_id, &["ticket:read"]),
                kind.id()
            )
            .await,
            Err(UseCaseError::Forbidden("user"))
        ));
        assert!(matches!(
            get(
                &world,
                &member(world.company_id, &["scale:read"]),
                kind.id()
            )
            .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }

    #[tokio::test]
    async fn a_kind_of_another_company_or_a_scale_discount_code_is_not_found() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let scale_code = world.store.discount_aliases()[0].id();
        let kind = test_kind(&world.store, &owner(world.company_id), "Umidade", true).await;

        assert!(matches!(
            get(&world, &owner(Uuid::now_v7()), kind.id()).await,
            Err(UseCaseError::NotFound("manual_discount_kind"))
        ));
        assert!(matches!(
            get(&world, &owner(world.company_id), scale_code).await,
            Err(UseCaseError::NotFound("manual_discount_kind"))
        ));
    }
}
