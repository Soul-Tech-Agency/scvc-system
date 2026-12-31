use std::sync::Arc;

use chrono::Utc;
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::ScaleLabels;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::usecases::rule;
use crate::enterprise::entities::scale::Scale;

const ENDED: &str = "O estorno automático foi encerrado. Toda exclusão ou alteração feita na balança espera a revisão de uma pessoa.";

/// The automatic reversal ended (user, 2026-12-29): it can only be turned off.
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
        if request.enabled {
            return Err(rule("auto_reversal_ended", ENDED));
        }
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

    fn stored_on(world: &World) {
        world.store.update_scale(world.scale.id(), |scale| {
            scale.turn_auto_resolve_on_for_test(Utc::now() - chrono::Duration::days(30))
        });
    }

    fn turn(world: &World, enabled: bool) -> SetScaleAutoReversalRequest {
        SetScaleAutoReversalRequest {
            id: world.scale.id(),
            enabled,
        }
    }

    #[tokio::test]
    async fn the_owner_turns_an_old_setting_off_once_with_an_audit() {
        let world = World::new();
        stored_on(&world);
        let owner = owner(world.company_id);

        for _ in 0..2 {
            let off = usecase(&world)
                .handle(&owner, turn(&world, false))
                .await
                .unwrap();
            assert!(off.data.auto_resolve_since().is_none());
            assert!(off.data.auto_resolve_enabled_by_user_id().is_none());
        }

        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "weighing.scale.auto_reversal_set");
        assert!(!actions[0].before.as_ref().unwrap()["auto_resolve_since"].is_null());
        assert!(actions[0].after.as_ref().unwrap()["auto_resolve_since"].is_null());
    }

    #[tokio::test]
    async fn nobody_turns_it_on_whatever_is_stored() {
        for on in [false, true] {
            let world = World::new();
            if on {
                stored_on(&world);
            }

            let refused = usecase(&world)
                .handle(&owner(world.company_id), turn(&world, true))
                .await;

            assert!(matches!(
                refused,
                Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
                    code: "auto_reversal_ended",
                    ..
                }))
            ));
            assert!(world.store.actions().is_empty());
            assert_eq!(
                world
                    .store
                    .scale(world.scale.id())
                    .unwrap()
                    .auto_resolve_since()
                    .is_some(),
                on
            );
        }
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
