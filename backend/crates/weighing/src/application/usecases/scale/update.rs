use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{NAME_IN_USE, ScaleLabels, check_responsible, scale_json};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::usecases::conflict;
use crate::enterprise::entities::scale::Scale;

pub struct UpdateScaleRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub responsible_user_id: Option<Uuid>,
}

pub struct UpdateScaleResponse {
    pub data: Scale,
    pub labels: ScaleLabels,
}

pub struct UpdateScaleUseCase {
    scale_repository: Arc<dyn ScaleRepository>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

impl UpdateScaleUseCase {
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
        request: UpdateScaleRequest,
    ) -> Result<UpdateScaleResponse, UseCaseError> {
        actor.require("scale:update")?;

        let mut scale = self
            .scale_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("scale"))?;
        let previous = scale.clone();
        if let Some(name) = &request.name {
            scale.rename(name)?;
        }
        if let Some(responsible_user_id) = request.responsible_user_id {
            scale.change_responsible(responsible_user_id);
        }

        if scale != previous {
            if scale.responsible_user_id() != previous.responsible_user_id() {
                check_responsible(
                    self.membership_directory.as_ref(),
                    actor.company_id(),
                    scale.responsible_user_id(),
                )
                .await?;
            }
            if scale.name() != previous.name()
                && self
                    .scale_repository
                    .name_taken(actor.company_id(), scale.name(), Some(scale.id()))
                    .await?
            {
                return Err(conflict("scale_name_in_use", NAME_IN_USE));
            }
            let action = ActionPerformed::new(actor, "weighing.scale.update", "scale", scale.id())
                .before(scale_json(&previous))
                .after(scale_json(&scale));
            self.scale_repository.save(&scale, &action).await?;
        }

        let labels = ScaleLabels::load(
            self.scale_repository.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            &[&scale],
        )
        .await?;
        Ok(UpdateScaleResponse {
            data: scale,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner, scale};

    fn usecase(world: &World) -> UpdateScaleUseCase {
        UpdateScaleUseCase::new(world.store.clone(), Arc::new(world.memberships()))
    }

    fn request(world: &World) -> UpdateScaleRequest {
        UpdateScaleRequest {
            id: world.scale.id(),
            name: None,
            responsible_user_id: None,
        }
    }

    #[tokio::test]
    async fn renames_the_scale_and_audits_before_and_after() {
        let world = World::new();

        let updated = usecase(&world)
            .handle(
                &member(world.company_id, &["scale:update"]),
                UpdateScaleRequest {
                    name: Some("Balança nova".to_string()),
                    ..request(&world)
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.name(), "Balança nova");
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "weighing.scale.update");
        assert_eq!(action.before.as_ref().unwrap()["name"], "Balança da matriz");
    }

    #[tokio::test]
    async fn a_new_responsible_must_read_tickets() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(world.company_id),
                    UpdateScaleRequest {
                        responsible_user_id: Some(Uuid::now_v7()),
                        ..request(&world)
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "invalid_responsible",
                ..
            }))
        ));
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_name_of_another_scale_is_a_conflict_and_no_change_writes_nothing() {
        let world = World::new();
        world
            .store
            .add_scale(scale(world.company_id, "Balança da filial"));

        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(world.company_id),
                    UpdateScaleRequest {
                        name: Some("Balança da filial".to_string()),
                        ..request(&world)
                    },
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "scale_name_in_use",
                ..
            })
        ));
        usecase(&world)
            .handle(
                &owner(world.company_id),
                UpdateScaleRequest {
                    name: Some("Balança da matriz".to_string()),
                    responsible_user_id: Some(world.scale.responsible_user_id()),
                    ..request(&world)
                },
            )
            .await
            .unwrap();
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn requires_scale_update_in_the_active_company() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(&member(world.company_id, &["scale:read"]), request(&world))
                .await,
            Err(UseCaseError::Forbidden("scale:update"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), request(&world))
                .await,
            Err(UseCaseError::NotFound("scale"))
        ));
    }
}
