use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::redo::{pair_manually, save_removal_with_redos};
use super::{
    TicketAliasMap, TicketLabels, TicketSources, chosen_reason, scale_removal_action,
    set_chosen_reason,
};
use crate::application::repositories::traits::ticket_repository::{Recorded, TicketRepository};
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::scale_review::ScaleRemovalStatus;
use crate::enterprise::value_objects::weights::moment;

pub struct KeepScaleRemovalRequest {
    pub id: Uuid,
    pub reason: Option<String>,
    pub note: Option<String>,
    pub redo_ticket_id: Option<Uuid>,
}

pub struct KeepScaleRemovalResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

pub struct KeepScaleRemovalUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

impl KeepScaleRemovalUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: KeepScaleRemovalRequest,
    ) -> Result<KeepScaleRemovalResponse, UseCaseError> {
        actor.require("ticket:update")?;
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;
        let reason = chosen_reason(request.reason.as_deref(), request.note.as_deref())?;

        let mut ticket = self
            .ticket_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        ticket.ensure_scale_removal_in(&[
            ScaleRemovalStatus::InReview,
            ScaleRemovalStatus::Excluded,
        ])?;
        let aliases =
            TicketAliasMap::load(&self.sources.aliases, actor.company_id(), &[&ticket]).await?;
        let now = moment(Utc::now());
        let reason_set = set_chosen_reason(actor, &mut ticket, reason, user_id, now, &aliases)?;
        let (writes, redos) = pair_manually(
            self.ticket_repository.as_ref(),
            actor,
            &ticket,
            request.redo_ticket_id,
            user_id,
            now,
        )
        .await?;
        let change = ticket.keep_scale_removal(user_id, now)?;
        let records: Vec<Recorded> = reason_set
            .into_iter()
            .map(Recorded::action)
            .chain(redos)
            .chain([Recorded::action(scale_removal_action(
                actor,
                "weighing.ticket.scale_removal_kept",
                &ticket,
                &change,
                &aliases,
            ))])
            .collect();
        let ticket =
            save_removal_with_redos(self.ticket_repository.as_ref(), &ticket, &records, &writes)
                .await?
                .unwrap_or(ticket);

        let labels = TicketLabels::load(&self.sources, actor.company_id(), &[&ticket]).await?;
        Ok(KeepScaleRemovalResponse {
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
    use crate::enterprise::value_objects::deletion_reason::DeletionReason;
    use crate::enterprise::value_objects::scale_review::ScaleRemovalStatus;
    use crate::enterprise::value_objects::stock_status::StockStatus;

    fn usecase(world: &World) -> KeepScaleRemovalUseCase {
        KeepScaleRemovalUseCase::new(world.store.clone(), world.sources())
    }

    fn keep(id: Uuid, reason: Option<&str>) -> KeepScaleRemovalRequest {
        KeepScaleRemovalRequest {
            id,
            reason: reason.map(str::to_string),
            note: None,
            redo_ticket_id: None,
        }
    }

    async fn in_review() -> (World, Uuid) {
        let world = World::new();
        let id = world.import(&owner(world.company_id)).await.id();
        world.detect_removal(id);
        (world, id)
    }

    fn rule(result: Result<KeepScaleRemovalResponse, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
            Err(other) => panic!("expected a rule, got {other:?}"),
            Ok(_) => panic!("expected a rule, got Ok"),
        }
    }

    #[tokio::test]
    async fn keeping_with_the_reason_in_the_form_records_both_with_who_and_when() {
        let (world, id) = in_review().await;
        let keeper = member(world.company_id, &["ticket:update"]);

        let kept = usecase(&world)
            .handle(&keeper, keep(id, Some("test")))
            .await
            .unwrap()
            .data;

        let removal = kept.pending_scale_removal().unwrap();
        assert_eq!(removal.status(), ScaleRemovalStatus::Kept);
        assert_eq!(removal.kept_by_user_id(), keeper.user_id());
        assert_eq!(removal.reason().unwrap().code().as_str(), "test");
        let stored = world.store.ticket(id).unwrap();
        assert_eq!(stored.version(), 1);
        assert_eq!(stored.pending_scale_removal(), Some(removal));
        let actions = world.store.actions();
        assert_eq!(
            actions
                .iter()
                .map(|a| a.action.as_str())
                .collect::<Vec<_>>(),
            [
                "weighing.ticket.scale_removal_reason_set",
                "weighing.ticket.scale_removal_kept"
            ]
        );
        assert_eq!(actions[1].before.as_ref().unwrap()["status"], "in_review");
        assert_eq!(actions[1].after.as_ref().unwrap()["status"], "kept");
        assert_eq!(actions[1].personal_fields, ["/reason_note"]);
    }

    #[tokio::test]
    async fn keeping_without_a_reason_is_refused_and_changes_nothing() {
        let (world, id) = in_review().await;

        assert_eq!(
            rule(
                usecase(&world)
                    .handle(&owner(world.company_id), keep(id, None))
                    .await
            ),
            "scale_removal_reason_required"
        );
        assert_eq!(
            world
                .store
                .ticket(id)
                .unwrap()
                .pending_scale_removal()
                .unwrap()
                .status(),
            ScaleRemovalStatus::InReview
        );
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_reason_set_before_is_enough_to_keep() {
        let (world, id) = in_review().await;
        world.give_removal_reason(id, "duplicate");

        usecase(&world)
            .handle(&owner(world.company_id), keep(id, None))
            .await
            .unwrap();

        assert_eq!(
            world
                .store
                .actions()
                .iter()
                .map(|a| a.action.as_str())
                .collect::<Vec<_>>(),
            ["weighing.ticket.scale_removal_kept"]
        );
    }

    #[tokio::test]
    async fn keeping_a_kept_ticket_or_one_never_deleted_is_refused() {
        let (world, id) = in_review().await;
        usecase(&world)
            .handle(&owner(world.company_id), keep(id, Some("test")))
            .await
            .unwrap();
        let clean = world
            .import_request({
                let mut request = world.request();
                request.external_id = "9002".to_string();
                request
            })
            .await;

        for target in [id, clean.id()] {
            assert_eq!(
                rule(
                    usecase(&world)
                        .handle(&owner(world.company_id), keep(target, Some("test")))
                        .await
                ),
                "scale_removal_not_in_review"
            );
        }
    }

    #[tokio::test]
    async fn an_excluded_ticket_kept_stays_reverted_for_a_person_to_repost() {
        let world = World::new().linked();
        let id = world.ticket_in(StockStatus::Reverted).await.id();
        world.detect_removal(id);
        world.store.update_ticket(id, |ticket| {
            let user = Uuid::now_v7();
            ticket
                .set_scale_removal_reason(
                    DeletionReason::chosen("test", None).unwrap(),
                    user,
                    Utc::now(),
                )
                .unwrap();
            ticket.revert_scale_removal(user, Utc::now()).unwrap();
        });

        let kept = usecase(&world)
            .handle(&owner(world.company_id), keep(id, None))
            .await
            .unwrap()
            .data;

        assert_eq!(kept.stock().status(), StockStatus::Reverted);
        assert!(!kept.held_by_scale_removal());
        assert!(kept.ensure_repostable().is_ok());
    }

    #[tokio::test]
    async fn an_invalid_reason_in_the_form_is_refused_before_anything() {
        let (world, id) = in_review().await;

        let result = usecase(&world)
            .handle(&owner(world.company_id), keep(id, Some("redone")))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "reason",
                ..
            }))
        ));
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn only_a_user_with_ticket_update_in_the_company_keeps() {
        let (world, id) = in_review().await;

        for actor in [
            member(world.company_id, &["ticket:read"]),
            integration(world.company_id, &["ticket:update"]),
        ] {
            assert!(matches!(
                usecase(&world).handle(&actor, keep(id, Some("test"))).await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
        assert!(matches!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), keep(id, Some("test")))
                .await,
            Err(UseCaseError::NotFound("ticket"))
        ));
        assert!(world.store.actions().is_empty());
    }
}
