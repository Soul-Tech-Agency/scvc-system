use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{KIND_IN_USE, KIND_IN_USE_MESSAGE, kind_json, require_write};
use crate::application::repositories::traits::manual_discount_kind_repository::{
    KindRemoval, ManualDiscountKindRepository, ManualDiscountKindView,
};
use crate::application::usecases::rule;
use crate::enterprise::entities::discount_alias::DiscountAlias;

pub struct RemoveManualDiscountKindRequest {
    pub id: Uuid,
}

pub struct RemoveManualDiscountKindResponse {
    pub data: ManualDiscountKindView,
}

pub struct RemoveManualDiscountKindUseCase {
    kind_repository: Arc<dyn ManualDiscountKindRepository>,
}

impl RemoveManualDiscountKindUseCase {
    pub fn new(kind_repository: Arc<dyn ManualDiscountKindRepository>) -> Self {
        Self { kind_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveManualDiscountKindRequest,
    ) -> Result<RemoveManualDiscountKindResponse, UseCaseError> {
        require_write(actor)?;
        let view = self
            .kind_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("manual_discount_kind"))?;
        if view.in_use {
            return Err(rule(KIND_IN_USE, KIND_IN_USE_MESSAGE));
        }
        let audit = |kind: &DiscountAlias| {
            ActionPerformed::new(
                actor,
                "weighing.manual_discount_kind.remove",
                "manual_discount_kind",
                kind.id(),
            )
            .before(kind_json(kind))
        };
        match self
            .kind_repository
            .remove(actor.company_id(), view.kind.id(), &audit)
            .await?
        {
            KindRemoval::Removed(kind) => Ok(RemoveManualDiscountKindResponse {
                data: ManualDiscountKindView {
                    kind,
                    in_use: false,
                },
            }),
            KindRemoval::InUse => Err(rule(KIND_IN_USE, KIND_IN_USE_MESSAGE)),
            KindRemoval::NotFound => Err(UseCaseError::NotFound("manual_discount_kind")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, integration, member, owner};
    use crate::application::usecases::manual_discount_kind::test_kind;

    async fn remove(
        world: &World,
        actor: &Actor,
        id: Uuid,
    ) -> Result<RemoveManualDiscountKindResponse, UseCaseError> {
        RemoveManualDiscountKindUseCase::new(world.store.clone())
            .handle(actor, RemoveManualDiscountKindRequest { id })
            .await
    }

    #[tokio::test]
    async fn an_unused_kind_is_deleted_with_an_audit_record() {
        let world = World::new();
        let kind = test_kind(&world.store, &owner(world.company_id), "Impureza", false).await;

        remove(
            &world,
            &member(world.company_id, &["discount_alias:update"]),
            kind.id(),
        )
        .await
        .unwrap();

        assert!(world.store.discount_aliases().is_empty());
        let action = world.store.actions().pop().unwrap();
        assert_eq!(action.action, "weighing.manual_discount_kind.remove");
        assert_eq!(action.before.as_ref().unwrap()["name"], "Impureza");
    }

    #[tokio::test]
    async fn readers_and_keys_never_delete_a_kind() {
        let world = World::new();
        let kind = test_kind(&world.store, &owner(world.company_id), "Impureza", false).await;

        assert!(matches!(
            remove(
                &world,
                &member(world.company_id, &["ticket:read"]),
                kind.id()
            )
            .await,
            Err(UseCaseError::Forbidden("discount_alias:update"))
        ));
        assert!(matches!(
            remove(
                &world,
                &integration(world.company_id, &["discount_alias:update"]),
                kind.id()
            )
            .await,
            Err(UseCaseError::Forbidden("user"))
        ));
        assert!(matches!(
            remove(&world, &owner(Uuid::now_v7()), kind.id()).await,
            Err(UseCaseError::NotFound("manual_discount_kind"))
        ));
        assert_eq!(world.store.discount_aliases().len(), 1);
    }
}
