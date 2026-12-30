use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::redo::{pair_manually, save_removal_with_redos};
use super::{TicketAliasMap, TicketLabels, TicketSources, chosen_reason, set_chosen_reason};
use crate::application::repositories::traits::ticket_repository::{Recorded, TicketRepository};
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::weights::moment;

pub struct SetScaleRemovalReasonRequest {
    pub id: Uuid,
    pub reason: Option<String>,
    pub note: Option<String>,
    pub redo_ticket_id: Option<Uuid>,
}

pub struct SetScaleRemovalReasonResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

pub struct SetScaleRemovalReasonUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

impl SetScaleRemovalReasonUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetScaleRemovalReasonRequest,
    ) -> Result<SetScaleRemovalReasonResponse, UseCaseError> {
        actor.require("ticket:update")?;
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;
        let reason = chosen_reason(
            Some(request.reason.as_deref().unwrap_or_default()),
            request.note.as_deref(),
        )?;

        let mut ticket = self
            .ticket_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        let aliases =
            TicketAliasMap::load(&self.sources.aliases, actor.company_id(), &[&ticket]).await?;
        let now = moment(Utc::now());
        let action = set_chosen_reason(actor, &mut ticket, reason, user_id, now, &aliases)?;
        let (writes, redos) = pair_manually(
            self.ticket_repository.as_ref(),
            actor,
            &ticket,
            request.redo_ticket_id,
            user_id,
            now,
        )
        .await?;
        let records: Vec<Recorded> = action
            .map(Recorded::action)
            .into_iter()
            .chain(redos)
            .collect();
        let ticket =
            save_removal_with_redos(self.ticket_repository.as_ref(), &ticket, &records, &writes)
                .await?
                .unwrap_or(ticket);

        let labels = TicketLabels::load(&self.sources, actor.company_id(), &[&ticket]).await?;
        Ok(SetScaleRemovalReasonResponse {
            data: ticket,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{World, integration, member, owner};

    fn usecase(world: &World) -> SetScaleRemovalReasonUseCase {
        SetScaleRemovalReasonUseCase::new(world.store.clone(), world.sources())
    }

    fn reason(id: Uuid, code: &str, note: Option<&str>) -> SetScaleRemovalReasonRequest {
        SetScaleRemovalReasonRequest {
            id,
            reason: Some(code.to_string()),
            note: note.map(str::to_string),
            redo_ticket_id: None,
        }
    }

    async fn deleted() -> (World, Uuid) {
        let world = World::new();
        let id = world.import(&owner(world.company_id)).await.id();
        world.detect_removal(id);
        (world, id)
    }

    fn invalid(result: Result<SetScaleRemovalReasonResponse, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
            Err(other) => panic!("expected an invalid field, got {other:?}"),
            Ok(_) => panic!("expected an invalid field, got Ok"),
        }
    }

    #[tokio::test]
    async fn a_person_sets_the_reason_with_who_and_when_and_it_is_audited() {
        let (world, id) = deleted().await;
        let person = member(world.company_id, &["ticket:update"]);

        let ticket = usecase(&world)
            .handle(&person, reason(id, "wrong_producer", None))
            .await
            .unwrap()
            .data;

        let removal = ticket.pending_scale_removal().unwrap();
        assert_eq!(removal.reason().unwrap().code().as_str(), "wrong_producer");
        assert_eq!(removal.reason_set_by_user_id(), person.user_id());
        assert!(removal.reason_set_at().is_some());
        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(
            actions[0].action,
            "weighing.ticket.scale_removal_reason_set"
        );
        assert!(actions[0].before.as_ref().unwrap()["reason"].is_null());
        assert_eq!(
            actions[0].after.as_ref().unwrap()["reason"],
            "wrong_producer"
        );
        assert_eq!(world.store.ticket(id).unwrap().version(), 1);
    }

    #[tokio::test]
    async fn changing_the_reason_later_keeps_each_version_in_the_audit() {
        let (world, id) = deleted().await;
        usecase(&world)
            .handle(&owner(world.company_id), reason(id, "test", None))
            .await
            .unwrap();

        usecase(&world)
            .handle(
                &owner(world.company_id),
                reason(id, "other", Some("Pesagem de calibração da balança")),
            )
            .await
            .unwrap();

        let actions = world.store.actions();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[1].before.as_ref().unwrap()["reason"], "test");
        assert_eq!(actions[1].after.as_ref().unwrap()["reason"], "other");
        assert_eq!(
            actions[1].after.as_ref().unwrap()["reason_note"],
            "Pesagem de calibração da balança"
        );
        assert_eq!(actions[1].personal_fields, ["/reason_note"]);
    }

    #[tokio::test]
    async fn the_same_reason_again_writes_nothing() {
        let (world, id) = deleted().await;
        usecase(&world)
            .handle(&owner(world.company_id), reason(id, "test", None))
            .await
            .unwrap();

        usecase(&world)
            .handle(&owner(world.company_id), reason(id, "test", None))
            .await
            .unwrap();

        assert_eq!(world.store.actions().len(), 1);
        assert_eq!(world.store.ticket(id).unwrap().version(), 1);
    }

    #[tokio::test]
    async fn other_needs_ten_characters_and_redone_or_an_unknown_code_is_refused() {
        let (world, id) = deleted().await;
        let actor = owner(world.company_id);

        assert_eq!(
            invalid(
                usecase(&world)
                    .handle(&actor, reason(id, "other", Some("curto")))
                    .await
            ),
            "note"
        );
        assert_eq!(
            invalid(
                usecase(&world)
                    .handle(&actor, reason(id, "redone", None))
                    .await
            ),
            "reason"
        );
        assert_eq!(
            invalid(
                usecase(&world)
                    .handle(&actor, reason(id, "lost", None))
                    .await
            ),
            "reason"
        );
        assert_eq!(
            invalid(
                usecase(&world)
                    .handle(
                        &actor,
                        SetScaleRemovalReasonRequest {
                            id,
                            reason: None,
                            note: None,
                            redo_ticket_id: None,
                        }
                    )
                    .await
            ),
            "reason"
        );
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn only_a_ticket_in_the_system_with_a_deletion_not_returned_carries_a_reason() {
        let world = World::new();
        let id = world.import(&owner(world.company_id)).await.id();

        assert!(matches!(
            usecase(&world)
                .handle(&owner(world.company_id), reason(id, "test", None))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "scale_removal_not_open",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn only_a_user_with_ticket_update_in_the_company_sets_it() {
        let (world, id) = deleted().await;

        for actor in [
            member(world.company_id, &["ticket:read"]),
            integration(world.company_id, &["ticket:update"]),
        ] {
            assert!(matches!(
                usecase(&world)
                    .handle(&actor, reason(id, "test", None))
                    .await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
        assert!(matches!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), reason(id, "test", None))
                .await,
            Err(UseCaseError::NotFound("ticket"))
        ));
    }
}
