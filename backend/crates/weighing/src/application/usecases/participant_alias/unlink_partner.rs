use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::participant_alias_repository::ParticipantAliasRepository;
use crate::application::usecases::require_system;

pub struct UnlinkPurgedPartnerRequest {
    pub partner_id: Uuid,
    pub inbox: InboxEntry,
}

pub struct UnlinkPurgedPartnerResponse {
    pub data: Option<i64>,
}

pub struct UnlinkPurgedPartnerUseCase {
    participant_alias_repository: Arc<dyn ParticipantAliasRepository>,
}

impl UnlinkPurgedPartnerUseCase {
    pub fn new(participant_alias_repository: Arc<dyn ParticipantAliasRepository>) -> Self {
        Self {
            participant_alias_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UnlinkPurgedPartnerRequest,
    ) -> Result<UnlinkPurgedPartnerResponse, UseCaseError> {
        require_system(actor)?;

        let linked = self
            .participant_alias_repository
            .count_linked(actor.company_id(), request.partner_id)
            .await?;
        if linked == 0 {
            self.participant_alias_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(UnlinkPurgedPartnerResponse { data: None });
        }

        let action = ActionPerformed::new(
            actor,
            "weighing.partner_purged",
            "partner",
            request.partner_id,
        )
        .after(json!({ "participant_aliases": linked }))
        .subject_ids([request.partner_id]);
        let unlinked = self
            .participant_alias_repository
            .unlink_partner(
                actor.company_id(),
                request.partner_id,
                &action,
                &request.inbox,
            )
            .await?;

        Ok(UnlinkPurgedPartnerResponse {
            data: unlinked.then_some(linked),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::PartnerType;

    use super::*;
    use crate::application::usecases::fixtures::{World, inbox, owner, system};
    use crate::enterprise::value_objects::participant_link::ParticipantLink;

    fn usecase(world: &World) -> UnlinkPurgedPartnerUseCase {
        UnlinkPurgedPartnerUseCase::new(world.store.clone())
    }

    #[tokio::test]
    async fn unlinks_every_alias_of_the_purged_partner_once() {
        let world = World::new().linked();
        let entry = inbox("weighing.PartnerPurged");
        let request = || UnlinkPurgedPartnerRequest {
            partner_id: world.marco,
            inbox: entry,
        };

        let first = usecase(&world)
            .handle(&system(world.company_id), request())
            .await
            .unwrap();
        let again = usecase(&world)
            .handle(&system(world.company_id), request())
            .await
            .unwrap();

        assert_eq!(first.data, Some(1));
        assert_eq!(again.data, None);
        assert_eq!(
            world.alias_of(PartnerType::Producer, "15").link(),
            ParticipantLink::Unlinked
        );
        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "weighing.partner_purged");
        assert_eq!(actions[0].after.as_ref().unwrap()["participant_aliases"], 1);
    }

    #[tokio::test]
    async fn the_record_names_the_purged_partner_and_holds_only_a_count() {
        let world = World::new().linked();

        usecase(&world)
            .handle(
                &system(world.company_id),
                UnlinkPurgedPartnerRequest {
                    partner_id: world.marco,
                    inbox: inbox("weighing.PartnerPurged"),
                },
            )
            .await
            .unwrap();

        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].entity, "partner");
        assert_eq!(actions[0].entity_id, world.marco);
        assert_eq!(actions[0].subject_ids, [world.marco]);
        assert!(actions[0].before.is_none());
        assert_eq!(
            actions[0].after.as_ref().unwrap(),
            &json!({ "participant_aliases": 1 })
        );
        assert!(actions[0].personal_fields.is_empty());
    }

    #[tokio::test]
    async fn a_partner_of_another_company_unlinks_nothing() {
        let world = World::new().linked();

        let response = usecase(&world)
            .handle(
                &system(Uuid::now_v7()),
                UnlinkPurgedPartnerRequest {
                    partner_id: world.marco,
                    inbox: inbox("weighing.PartnerPurged"),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data, None);
        assert_eq!(
            world.alias_of(PartnerType::Producer, "15").partner_id(),
            Some(world.marco)
        );
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let world = World::new().linked();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(world.company_id),
                    UnlinkPurgedPartnerRequest {
                        partner_id: world.marco,
                        inbox: inbox("weighing.PartnerPurged"),
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
