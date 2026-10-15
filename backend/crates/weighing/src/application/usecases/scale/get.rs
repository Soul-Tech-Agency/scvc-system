use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::ScaleLabels;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::enterprise::entities::scale::Scale;

pub struct GetScaleRequest {
    pub id: Uuid,
}

pub struct GetScaleResponse {
    pub data: Scale,
    pub labels: ScaleLabels,
}

pub struct GetScaleUseCase {
    scale_repository: Arc<dyn ScaleRepository>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

impl GetScaleUseCase {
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
        request: GetScaleRequest,
    ) -> Result<GetScaleResponse, UseCaseError> {
        actor.require("scale:read")?;

        let scale = self
            .scale_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("scale"))?;
        let labels = ScaleLabels::load(
            self.scale_repository.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            &[&scale],
        )
        .await?;

        Ok(GetScaleResponse {
            data: scale,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};

    fn usecase(world: &World) -> GetScaleUseCase {
        GetScaleUseCase::new(world.store.clone(), Arc::new(world.memberships()))
    }

    #[tokio::test]
    async fn returns_the_scale_with_its_responsible_and_its_last_ticket() {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &["scale:read"]),
                GetScaleRequest {
                    id: world.scale.id(),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data, world.scale);
        assert_eq!(
            response
                .labels
                .responsible_name(world.scale.responsible_user_id()),
            Some("Ana Souza")
        );
        assert_eq!(
            response.labels.last_ticket_at(world.scale.id()),
            Some(ticket.created_at())
        );
    }

    #[tokio::test]
    async fn a_removed_scale_or_one_of_another_company_is_not_found() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    GetScaleRequest {
                        id: world.scale.id()
                    }
                )
                .await,
            Err(UseCaseError::NotFound("scale"))
        ));
        world
            .store
            .update_scale(world.scale.id(), |scale| scale.remove());
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(world.company_id),
                    GetScaleRequest {
                        id: world.scale.id()
                    }
                )
                .await,
            Err(UseCaseError::NotFound("scale"))
        ));
    }

    #[tokio::test]
    async fn requires_scale_read() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["ticket:read"]),
                    GetScaleRequest {
                        id: world.scale.id()
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("scale:read"))
        ));
    }
}
