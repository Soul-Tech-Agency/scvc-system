use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::labels;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::participant_alias_repository::ParticipantAliasRepository;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::usecases::AliasLabels;
use crate::enterprise::entities::participant_alias::ParticipantAlias;

pub struct GetParticipantAliasRequest {
    pub id: Uuid,
}

pub struct GetParticipantAliasResponse {
    pub data: ParticipantAlias,
    pub labels: AliasLabels,
}

pub struct GetParticipantAliasUseCase {
    participant_alias_repository: Arc<dyn ParticipantAliasRepository>,
    scale_repository: Arc<dyn ScaleRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
}

impl GetParticipantAliasUseCase {
    pub fn new(
        participant_alias_repository: Arc<dyn ParticipantAliasRepository>,
        scale_repository: Arc<dyn ScaleRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
    ) -> Self {
        Self {
            participant_alias_repository,
            scale_repository,
            partner_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetParticipantAliasRequest,
    ) -> Result<GetParticipantAliasResponse, UseCaseError> {
        actor.require("participant_alias:read")?;

        let alias = self
            .participant_alias_repository
            .find_scale_alias(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("participant_alias"))?;
        let labels = labels(
            self.scale_repository.as_ref(),
            self.partner_directory.as_ref(),
            actor.company_id(),
            &[&alias],
        )
        .await?;

        Ok(GetParticipantAliasResponse {
            data: alias,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::PartnerType;

    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};

    fn usecase(world: &World) -> GetParticipantAliasUseCase {
        GetParticipantAliasUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.partners()),
        )
    }

    #[tokio::test]
    async fn returns_the_alias_with_its_scale_and_partner_names() {
        let world = World::new().linked();
        let alias = world.alias_of(PartnerType::Producer, "15");

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &["participant_alias:read"]),
                GetParticipantAliasRequest { id: alias.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.data, alias);
        assert_eq!(
            response.labels.scale_name(world.scale.id()),
            Some("Balança da matriz")
        );
        assert_eq!(
            response.labels.link_name(world.marco),
            Some("Marco Antonio da Silva")
        );
    }

    #[tokio::test]
    async fn requires_participant_alias_read_in_the_active_company() {
        let world = World::new().linked();
        let alias = world.alias_of(PartnerType::Producer, "15");

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["ticket:read"]),
                    GetParticipantAliasRequest { id: alias.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("participant_alias:read"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    GetParticipantAliasRequest { id: alias.id() }
                )
                .await,
            Err(UseCaseError::NotFound("participant_alias"))
        ));
    }
}
