use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ScaleLabels, scale_json};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::enterprise::entities::scale::Scale;

pub struct RemoveScaleRequest {
    pub id: Uuid,
}

pub struct RemoveScaleResponse {
    pub data: Scale,
    pub labels: ScaleLabels,
}

pub struct RemoveScaleUseCase {
    scale_repository: Arc<dyn ScaleRepository>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

impl RemoveScaleUseCase {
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
        request: RemoveScaleRequest,
    ) -> Result<RemoveScaleResponse, UseCaseError> {
        actor.require("scale:delete")?;

        let mut scale = self
            .scale_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("scale"))?;
        let before = scale_json(&scale);
        scale.remove();
        let action = ActionPerformed::new(actor, "weighing.scale.remove", "scale", scale.id())
            .before(before)
            .after(scale_json(&scale));
        self.scale_repository.save(&scale, &action).await?;

        let labels = ScaleLabels::load(
            self.scale_repository.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            &[&scale],
        )
        .await?;
        Ok(RemoveScaleResponse {
            data: scale,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};

    fn usecase(world: &World) -> RemoveScaleUseCase {
        RemoveScaleUseCase::new(world.store.clone(), Arc::new(world.memberships()))
    }

    #[tokio::test]
    async fn a_removed_scale_keeps_its_tickets_and_aliases() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;

        let removed = usecase(&world)
            .handle(
                &member(world.company_id, &["scale:delete"]),
                RemoveScaleRequest {
                    id: world.scale.id(),
                },
            )
            .await
            .unwrap()
            .data;

        assert!(removed.is_removed());
        assert_eq!(world.store.tickets().len(), 1);
        assert_eq!(world.store.product_aliases().len(), 1);
        assert!(world.store.scale(world.scale.id()).unwrap().is_removed());
    }

    #[tokio::test]
    async fn requires_scale_delete_in_the_active_company() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["scale:update"]),
                    RemoveScaleRequest {
                        id: world.scale.id()
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("scale:delete"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    RemoveScaleRequest {
                        id: world.scale.id()
                    }
                )
                .await,
            Err(UseCaseError::NotFound("scale"))
        ));
    }
}
