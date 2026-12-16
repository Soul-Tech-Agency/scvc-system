use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::{kind_json, name_in_use, require_write};
use crate::application::repositories::traits::manual_discount_kind_repository::{
    KindWrite, ManualDiscountKindRepository,
};
use crate::enterprise::entities::discount_alias::DiscountAlias;
use crate::enterprise::entities::scale::Scale;
use crate::enterprise::value_objects::discount_values::discount_unit;
use crate::enterprise::value_objects::manual_ticket::manual_discount_kind_name;

pub struct RegisterManualDiscountKindRequest {
    pub name: String,
    pub moisture: bool,
    pub unit: Option<String>,
}

pub struct RegisterManualDiscountKindResponse {
    pub data: DiscountAlias,
}

pub struct RegisterManualDiscountKindUseCase {
    kind_repository: Arc<dyn ManualDiscountKindRepository>,
}

impl RegisterManualDiscountKindUseCase {
    pub fn new(kind_repository: Arc<dyn ManualDiscountKindRepository>) -> Self {
        Self { kind_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterManualDiscountKindRequest,
    ) -> Result<RegisterManualDiscountKindResponse, UseCaseError> {
        let user_id = require_write(actor)?;
        let name = manual_discount_kind_name(&request.name)?;
        let unit = discount_unit(request.unit.as_deref())?;
        let build = |scale: &Scale| {
            let kind = DiscountAlias::new_manual_kind(
                actor.company_id(),
                scale.id(),
                &name,
                request.moisture,
                unit.as_deref(),
            )?;
            let action = ActionPerformed::new(
                actor,
                "weighing.manual_discount_kind.register",
                "manual_discount_kind",
                kind.id(),
            )
            .after(kind_json(&kind));
            Ok((kind, action))
        };
        match self
            .kind_repository
            .register(actor.company_id(), user_id, &build)
            .await?
        {
            KindWrite::Saved(kind) => Ok(RegisterManualDiscountKindResponse { data: kind }),
            KindWrite::NameInUse => Err(name_in_use()),
        }
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::traits::scale_repository::ScaleRepository;
    use crate::application::usecases::fixtures::{World, integration, member, owner};

    fn request(name: &str, moisture: bool) -> RegisterManualDiscountKindRequest {
        RegisterManualDiscountKindRequest {
            name: name.to_string(),
            moisture,
            unit: None,
        }
    }

    async fn register(
        world: &World,
        actor: &Actor,
        name: &str,
    ) -> Result<RegisterManualDiscountKindResponse, UseCaseError> {
        RegisterManualDiscountKindUseCase::new(world.store.clone())
            .handle(actor, request(name, true))
            .await
    }

    #[tokio::test]
    async fn the_owner_creates_a_moisture_kind_on_the_hidden_manual_scale_with_an_audit_record() {
        let world = World::new();

        let kind = register(&world, &owner(world.company_id), " Umidade ")
            .await
            .unwrap()
            .data;

        let manual = world.store.manual(world.company_id).await.unwrap().unwrap();
        assert_eq!(kind.scale_id(), manual.id());
        assert_eq!(kind.name(), Some("Umidade"));
        assert!(kind.moisture());
        let action = world.store.actions().pop().unwrap();
        assert_eq!(action.action, "weighing.manual_discount_kind.register");
        assert_eq!(action.after.as_ref().unwrap()["name"], "Umidade");
        assert_eq!(action.after.as_ref().unwrap()["moisture"], true);
        assert!(action.after.as_ref().unwrap().get("scale_id").is_none());
        assert!(action.personal_fields.is_empty());
        assert!(action.subject_ids.is_empty());
    }

    #[tokio::test]
    async fn a_member_with_discount_alias_update_creates_a_kind() {
        let world = World::new();

        assert!(
            register(
                &world,
                &member(world.company_id, &["discount_alias:update"]),
                "Impureza"
            )
            .await
            .is_ok()
        );
    }

    #[tokio::test]
    async fn readers_and_integration_keys_never_create_a_kind() {
        let world = World::new();
        for granted in ["manual_ticket:create", "ticket:read", "discount_alias:read"] {
            assert!(matches!(
                register(&world, &member(world.company_id, &[granted]), "Impureza").await,
                Err(UseCaseError::Forbidden("discount_alias:update"))
            ));
        }
        assert!(matches!(
            register(
                &world,
                &integration(world.company_id, &["discount_alias:update"]),
                "Impureza"
            )
            .await,
            Err(UseCaseError::Forbidden("user"))
        ));
        assert!(world.store.discount_aliases().is_empty());
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_name_used_by_another_kind_ignoring_case_and_accents_is_a_conflict() {
        let world = World::new();
        register(&world, &owner(world.company_id), "Grãos ardidos")
            .await
            .unwrap();

        let result = register(&world, &owner(world.company_id), "GRAOS  ARDIDOS").await;

        assert!(matches!(
            result,
            Err(UseCaseError::Conflict {
                code: "manual_discount_kind_name_in_use",
                ..
            })
        ));
        assert_eq!(world.store.discount_aliases().len(), 1);
    }

    #[tokio::test]
    async fn another_company_may_use_the_same_name() {
        let world = World::new();
        register(&world, &owner(world.company_id), "Umidade")
            .await
            .unwrap();

        assert!(
            register(&world, &owner(Uuid::now_v7()), "Umidade")
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn an_invalid_name_writes_nothing() {
        let world = World::new();

        assert!(matches!(
            register(&world, &owner(world.company_id), "ab").await,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "name",
                ..
            }))
        ));
        assert!(
            world
                .store
                .manual(world.company_id)
                .await
                .unwrap()
                .is_none()
        );
    }
}
