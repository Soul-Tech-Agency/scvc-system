use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{kind_json, name_in_use, require_write};
use crate::application::repositories::traits::manual_discount_kind_repository::{
    KindWrite, ManualDiscountKindRepository, ManualDiscountKindView,
};

pub struct UpdateManualDiscountKindRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub moisture: Option<bool>,
}

pub struct UpdateManualDiscountKindResponse {
    pub data: ManualDiscountKindView,
}

pub struct UpdateManualDiscountKindUseCase {
    kind_repository: Arc<dyn ManualDiscountKindRepository>,
}

impl UpdateManualDiscountKindUseCase {
    pub fn new(kind_repository: Arc<dyn ManualDiscountKindRepository>) -> Self {
        Self { kind_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateManualDiscountKindRequest,
    ) -> Result<UpdateManualDiscountKindResponse, UseCaseError> {
        require_write(actor)?;
        let ManualDiscountKindView { kind, in_use } = self
            .kind_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("manual_discount_kind"))?;
        let previous = kind.clone();
        let mut kind = kind;
        if let Some(name) = request.name.as_deref() {
            kind.rename_kind(name)?;
        }
        if let Some(moisture) = request.moisture {
            kind.mark_moisture(moisture);
        }
        if kind == previous {
            return Ok(UpdateManualDiscountKindResponse {
                data: ManualDiscountKindView { kind, in_use },
            });
        }
        let action = ActionPerformed::new(
            actor,
            "weighing.manual_discount_kind.update",
            "manual_discount_kind",
            kind.id(),
        )
        .before(kind_json(&previous))
        .after(kind_json(&kind));
        match self.kind_repository.update(&kind, &action).await? {
            KindWrite::Saved(kind) => Ok(UpdateManualDiscountKindResponse {
                data: ManualDiscountKindView { kind, in_use },
            }),
            KindWrite::NameInUse => Err(name_in_use()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, integration, member, owner};
    use crate::application::usecases::manual_discount_kind::test_kind;

    fn request(
        id: Uuid,
        name: Option<&str>,
        moisture: Option<bool>,
    ) -> UpdateManualDiscountKindRequest {
        UpdateManualDiscountKindRequest {
            id,
            name: name.map(str::to_string),
            moisture,
        }
    }

    async fn update(
        world: &World,
        actor: &Actor,
        request: UpdateManualDiscountKindRequest,
    ) -> Result<UpdateManualDiscountKindResponse, UseCaseError> {
        UpdateManualDiscountKindUseCase::new(world.store.clone())
            .handle(actor, request)
            .await
    }

    #[tokio::test]
    async fn renames_and_marks_a_kind_with_the_before_and_after_in_the_audit() {
        let world = World::new();
        let kind = test_kind(&world.store, &owner(world.company_id), "Umidad", false).await;

        let updated = update(
            &world,
            &member(world.company_id, &["discount_alias:update"]),
            request(kind.id(), Some("Umidade"), Some(true)),
        )
        .await
        .unwrap();

        assert_eq!(updated.data.kind.name(), Some("Umidade"));
        assert!(updated.data.kind.moisture());
        let action = world.store.actions().pop().unwrap();
        assert_eq!(action.action, "weighing.manual_discount_kind.update");
        assert_eq!(action.before.as_ref().unwrap()["name"], "Umidad");
        assert_eq!(action.after.as_ref().unwrap()["name"], "Umidade");
        assert_eq!(action.after.as_ref().unwrap()["moisture"], true);
    }

    #[tokio::test]
    async fn an_unchanged_kind_writes_nothing() {
        let world = World::new();
        let kind = test_kind(&world.store, &owner(world.company_id), "Umidade", true).await;
        let before = world.store.actions().len();

        update(
            &world,
            &owner(world.company_id),
            request(kind.id(), Some(" Umidade "), Some(true)),
        )
        .await
        .unwrap();

        assert_eq!(world.store.actions().len(), before);
    }

    #[tokio::test]
    async fn renaming_to_the_name_of_another_kind_is_a_conflict() {
        let world = World::new();
        let creator = owner(world.company_id);
        test_kind(&world.store, &creator, "Impureza", false).await;
        let kind = test_kind(&world.store, &creator, "Umidade", true).await;

        assert!(matches!(
            update(&world, &creator, request(kind.id(), Some("impureza"), None)).await,
            Err(UseCaseError::Conflict {
                code: "manual_discount_kind_name_in_use",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn readers_keys_and_other_companies_never_change_a_kind() {
        let world = World::new();
        let kind = test_kind(&world.store, &owner(world.company_id), "Umidade", true).await;

        for granted in ["manual_ticket:create", "ticket:read", "discount_alias:read"] {
            assert!(matches!(
                update(
                    &world,
                    &member(world.company_id, &[granted]),
                    request(kind.id(), None, Some(false))
                )
                .await,
                Err(UseCaseError::Forbidden("discount_alias:update"))
            ));
        }
        assert!(matches!(
            update(
                &world,
                &integration(world.company_id, &["discount_alias:update"]),
                request(kind.id(), None, Some(false))
            )
            .await,
            Err(UseCaseError::Forbidden("user"))
        ));
        assert!(matches!(
            update(
                &world,
                &owner(Uuid::now_v7()),
                request(kind.id(), None, Some(false))
            )
            .await,
            Err(UseCaseError::NotFound("manual_discount_kind"))
        ));
        assert!(world.store.discount_aliases()[0].moisture());
    }
}
