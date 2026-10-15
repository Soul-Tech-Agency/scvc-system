use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ScaleLabels, scale_json};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::usecases::rule;
use crate::enterprise::entities::scale::Scale;

pub struct PurgeScaleRequest {
    pub id: Uuid,
}

pub struct PurgeScaleResponse {
    pub data: Scale,
    pub labels: ScaleLabels,
}

pub struct PurgeScaleUseCase {
    scale_repository: Arc<dyn ScaleRepository>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

impl PurgeScaleUseCase {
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
        request: PurgeScaleRequest,
    ) -> Result<PurgeScaleResponse, UseCaseError> {
        actor.require_owner()?;

        let scale = self
            .scale_repository
            .find_any(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("scale"))?;
        if self
            .scale_repository
            .has_tickets(actor.company_id(), scale.id())
            .await?
        {
            return Err(rule(
                "scale_has_tickets",
                "A balança tem tickets e não pode ser apagada. Apague os tickets dela antes.",
            ));
        }
        let labels = ScaleLabels::load(
            self.scale_repository.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            &[&scale],
        )
        .await?;
        let action = ActionPerformed::new(actor, "weighing.scale.purge", "scale", scale.id())
            .before(scale_json(&scale));
        self.scale_repository.purge(&scale, &action).await?;

        Ok(PurgeScaleResponse {
            data: scale,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};
    use crate::enterprise::entities::product_alias::ProductAlias;

    fn usecase(world: &World) -> PurgeScaleUseCase {
        PurgeScaleUseCase::new(world.store.clone(), Arc::new(world.memberships()))
    }

    #[tokio::test]
    async fn purges_a_scale_without_tickets_with_its_aliases() {
        let world = World::new();
        world.store.add_product_alias(
            ProductAlias::new(world.company_id, world.scale.id(), "3", Some("SOJA")).unwrap(),
        );
        world
            .store
            .update_scale(world.scale.id(), |scale| scale.remove());

        let purged = usecase(&world)
            .handle(
                &owner(world.company_id),
                PurgeScaleRequest {
                    id: world.scale.id(),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(purged.id(), world.scale.id());
        assert!(world.store.scale(world.scale.id()).is_none());
        assert!(world.store.product_aliases().is_empty());
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "weighing.scale.purge");
        assert!(action.after.is_none());
    }

    #[tokio::test]
    async fn a_scale_with_tickets_is_not_purged() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;

        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(world.company_id),
                    PurgeScaleRequest {
                        id: world.scale.id()
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "scale_has_tickets",
                ..
            }))
        ));
        assert!(world.store.scale(world.scale.id()).is_some());
    }

    #[tokio::test]
    async fn only_an_owner_of_the_company_purges() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["scale:delete"]),
                    PurgeScaleRequest {
                        id: world.scale.id()
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    PurgeScaleRequest {
                        id: world.scale.id()
                    }
                )
                .await,
            Err(UseCaseError::NotFound("scale"))
        ));
    }
}
