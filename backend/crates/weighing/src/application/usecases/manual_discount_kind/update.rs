use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{kind_json, name_in_use, require_write};
use crate::application::repositories::traits::manual_discount_kind_repository::{
    KindUpdate, ManualDiscountKindRepository, ManualDiscountKindView,
};
use crate::enterprise::entities::discount_alias::DiscountAlias;
use crate::enterprise::value_objects::discount_values::discount_unit;
use crate::enterprise::value_objects::manual_ticket::manual_discount_kind_name;

pub struct UpdateManualDiscountKindRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub moisture: Option<bool>,
    pub unit: Option<Option<String>>,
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
        let name = request
            .name
            .as_deref()
            .map(manual_discount_kind_name)
            .transpose()?;
        let unit = request
            .unit
            .as_ref()
            .map(|unit| discount_unit(unit.as_deref()))
            .transpose()?;
        let in_use = self
            .kind_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("manual_discount_kind"))?
            .in_use;
        let apply = |current: &DiscountAlias| {
            let mut kind = current.clone();
            if let Some(name) = &name {
                kind.rename_kind(name)?;
            }
            if let Some(moisture) = request.moisture {
                kind.mark_moisture(moisture);
            }
            if let Some(unit) = &unit {
                kind.change_unit(unit.as_deref())?;
            }
            if kind == *current {
                return Ok(None);
            }
            let action = ActionPerformed::new(
                actor,
                "weighing.manual_discount_kind.update",
                "manual_discount_kind",
                kind.id(),
            )
            .before(kind_json(current))
            .after(kind_json(&kind));
            Ok(Some((kind, action)))
        };
        match self
            .kind_repository
            .update(actor.company_id(), request.id, &apply)
            .await?
        {
            KindUpdate::Saved(kind) | KindUpdate::Unchanged(kind) => {
                Ok(UpdateManualDiscountKindResponse {
                    data: ManualDiscountKindView { kind, in_use },
                })
            }
            KindUpdate::NameInUse => Err(name_in_use()),
            KindUpdate::NotFound => Err(UseCaseError::NotFound("manual_discount_kind")),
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
            unit: None,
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

    fn unit_request(id: Uuid, unit: Option<Option<&str>>) -> UpdateManualDiscountKindRequest {
        UpdateManualDiscountKindRequest {
            unit: unit.map(|unit| unit.map(str::to_string)),
            ..request(id, None, None)
        }
    }

    #[tokio::test]
    async fn sets_changes_and_clears_a_unit_and_a_blank_unit_is_none() {
        let world = World::new();
        let actor = owner(world.company_id);
        let kind = test_kind(&world.store, &actor, "Umidade", true).await;

        let set = update(&world, &actor, unit_request(kind.id(), Some(Some(" % "))))
            .await
            .unwrap();
        let renamed = update(
            &world,
            &actor,
            UpdateManualDiscountKindRequest {
                name: Some("Umidade final".to_string()),
                ..unit_request(kind.id(), None)
            },
        )
        .await
        .unwrap();
        let blank = update(&world, &actor, unit_request(kind.id(), Some(Some("   "))))
            .await
            .unwrap();
        let again = update(&world, &actor, unit_request(kind.id(), Some(None)))
            .await
            .unwrap();

        assert_eq!(set.data.kind.unit(), Some("%"));
        assert_eq!(renamed.data.kind.unit(), Some("%"));
        assert_eq!(blank.data.kind.unit(), None);
        assert_eq!(again.data.kind.unit(), None);
        let actions: Vec<_> = world
            .store
            .actions()
            .into_iter()
            .filter(|action| action.action == "weighing.manual_discount_kind.update")
            .collect();
        assert_eq!(actions.len(), 3);
        assert!(actions[0].before.as_ref().unwrap()["unit"].is_null());
        assert_eq!(actions[0].after.as_ref().unwrap()["unit"], "%");
        assert_eq!(actions[2].before.as_ref().unwrap()["unit"], "%");
        assert!(actions[2].after.as_ref().unwrap()["unit"].is_null());
    }

    #[tokio::test]
    async fn refuses_a_unit_of_11_characters_or_with_a_control_character_and_writes_nothing() {
        let world = World::new();
        let actor = owner(world.company_id);
        let kind = test_kind(&world.store, &actor, "Umidade", true).await;
        let before = world.store.actions().len();

        let ten = update(
            &world,
            &actor,
            unit_request(kind.id(), Some(Some("çççççççççç"))),
        )
        .await;
        let long = update(
            &world,
            &actor,
            unit_request(kind.id(), Some(Some("12345678901"))),
        )
        .await;
        let control = update(
            &world,
            &actor,
            unit_request(kind.id(), Some(Some("g\r\nL"))),
        )
        .await;

        assert!(ten.is_ok());
        assert!(matches!(
            long,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "unit",
                ..
            }))
        ));
        assert!(matches!(
            control,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "unit",
                ..
            }))
        ));
        assert_eq!(world.store.actions().len(), before + 1);
        assert_eq!(world.store.discount_aliases()[0].unit(), Some("çççççççççç"));
    }

    #[tokio::test]
    async fn an_invalid_unit_is_refused_before_the_kind_is_looked_up() {
        let world = World::new();

        let result = update(
            &world,
            &owner(world.company_id),
            unit_request(Uuid::now_v7(), Some(Some("12345678901"))),
        )
        .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "unit",
                ..
            }))
        ));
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
