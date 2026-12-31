use std::sync::Arc;

use chrono::Utc;
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::ScaleLabels;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::enterprise::entities::scale::Scale;

pub struct SetScaleAutoReversalRequest {
    pub id: Uuid,
    pub enabled: bool,
}

pub struct SetScaleAutoReversalResponse {
    pub data: Scale,
    pub labels: ScaleLabels,
}

pub struct SetScaleAutoReversalUseCase {
    scale_repository: Arc<dyn ScaleRepository>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

fn auto_reversal_json(scale: &Scale) -> Value {
    json!({
        "auto_resolve_since": scale.auto_resolve_since(),
        "auto_resolve_enabled_by_user_id": scale.auto_resolve_enabled_by_user_id(),
    })
}

impl SetScaleAutoReversalUseCase {
    pub fn new(
        scale_repository: Arc<dyn ScaleRepository>,
        membership_directory: Arc<dyn MembershipDirectory>,
    ) -> Self {
        Self {
            scale_repository,
            membership_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetScaleAutoReversalRequest,
    ) -> Result<SetScaleAutoReversalResponse, UseCaseError> {
        actor.require_owner()?;
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("owner"))?;

        let mut scale = self
            .scale_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("scale"))?;
        let before = auto_reversal_json(&scale);
        if scale.turn_auto_reversal(request.enabled, user_id, Utc::now()) {
            let action = ActionPerformed::new(
                actor,
                "weighing.scale.auto_reversal_set",
                "scale",
                scale.id(),
            )
            .before(before)
            .after(auto_reversal_json(&scale));
            self.scale_repository
                .set_auto_reversal(&scale, &action)
                .await?;
        }

        let labels = ScaleLabels::load(
            self.scale_repository.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            &[&scale],
        )
        .await?;
        Ok(SetScaleAutoReversalResponse {
            data: scale,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, integration, member, owner};

    fn usecase(world: &World) -> SetScaleAutoReversalUseCase {
        SetScaleAutoReversalUseCase::new(world.store.clone(), Arc::new(world.memberships()))
    }

    fn turn(world: &World, enabled: bool) -> SetScaleAutoReversalRequest {
        SetScaleAutoReversalRequest {
            id: world.scale.id(),
            enabled,
        }
    }

    #[tokio::test]
    async fn the_owner_turns_it_on_from_now_and_off_with_an_audit_each_time() {
        let world = World::new();
        let owner = owner(world.company_id);
        let before = Utc::now();

        let on = usecase(&world)
            .handle(&owner, turn(&world, true))
            .await
            .unwrap();

        let since = on.data.auto_resolve_since().unwrap();
        assert!(since >= before - chrono::Duration::milliseconds(1));
        assert_eq!(on.data.auto_resolve_enabled_by_user_id(), owner.user_id());
        assert_eq!(on.labels.auto_reversal(world.scale.id()).daily_cap, 3);
        let off = usecase(&world)
            .handle(&owner, turn(&world, false))
            .await
            .unwrap();
        assert!(off.data.auto_resolve_since().is_none());
        assert!(
            world
                .store
                .scale(world.scale.id())
                .unwrap()
                .auto_resolve_since()
                .is_none()
        );
        let actions = world.store.actions();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].action, "weighing.scale.auto_reversal_set");
        assert!(actions[0].before.as_ref().unwrap()["auto_resolve_since"].is_null());
        assert!(!actions[0].after.as_ref().unwrap()["auto_resolve_since"].is_null());
    }

    #[tokio::test]
    async fn repeating_the_current_state_keeps_the_first_time_and_writes_nothing() {
        let world = World::new();
        let owner = owner(world.company_id);
        let first = usecase(&world)
            .handle(&owner, turn(&world, true))
            .await
            .unwrap()
            .data;

        let again = usecase(&world)
            .handle(&owner, turn(&world, true))
            .await
            .unwrap()
            .data;

        assert_eq!(again.auto_resolve_since(), first.auto_resolve_since());
        assert_eq!(world.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn only_an_owner_of_the_company_switches_it() {
        let world = World::new();

        for actor in [
            member(world.company_id, &["scale:update", "ticket:update"]),
            integration(world.company_id, &["scale:update"]),
        ] {
            assert!(matches!(
                usecase(&world).handle(&actor, turn(&world, true)).await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
        assert!(matches!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), turn(&world, true))
                .await,
            Err(UseCaseError::NotFound("scale"))
        ));
        assert!(world.store.actions().is_empty());
    }
}
