use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::linked_undo::LinkedUndo;
use super::redo::{pair_manually, save_removal_with_redos};
use super::{
    TicketAliasMap, TicketLabels, TicketSources, chosen_reason, reversal_requested,
    scale_removal_action, set_chosen_reason, stock_json, undone_json,
};
use crate::application::repositories::traits::ticket_repository::{Recorded, TicketRepository};
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::scale_review::ScaleRemovalStatus;
use crate::enterprise::value_objects::weights::moment;

pub struct RevertScaleRemovalRequest {
    pub id: Uuid,
    pub reason: Option<String>,
    pub note: Option<String>,
    pub redo_ticket_id: Option<Uuid>,
}

pub struct RevertScaleRemovalResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

pub struct RevertScaleRemovalUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
    linked_undo: LinkedUndo,
}

impl RevertScaleRemovalUseCase {
    pub fn new(
        ticket_repository: Arc<dyn TicketRepository>,
        sources: TicketSources,
        linked_undo: LinkedUndo,
    ) -> Self {
        Self {
            ticket_repository,
            sources,
            linked_undo,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RevertScaleRemovalRequest,
    ) -> Result<RevertScaleRemovalResponse, UseCaseError> {
        actor.require("ticket:update")?;
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;
        let reason = chosen_reason(request.reason.as_deref(), request.note.as_deref())?;

        let mut ticket = self
            .ticket_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        ticket.ensure_scale_removal_in(&[ScaleRemovalStatus::InReview])?;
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
        let stock_before = stock_json(&ticket);
        let reversal = ticket.revert_scale_removal(user_id, now)?;
        let mut records: Vec<Recorded> = reason_set
            .into_iter()
            .map(Recorded::action)
            .chain(redos)
            .collect();
        records.push(Recorded::action(scale_removal_action(
            actor,
            "weighing.ticket.scale_removal_reverted_by_user",
            &ticket,
            &reversal.change,
            &aliases,
        )));
        if let Some(movement_id) = reversal.movement_id {
            let links = self.linked_undo.check(actor, ticket.id()).await?;
            records.push(Recorded {
                action: ActionPerformed::new(
                    actor,
                    "weighing.ticket.revert",
                    "ticket",
                    ticket.id(),
                )
                .before(stock_before)
                .after(undone_json(&ticket, &links)),
                events: vec![reversal_requested(actor, &ticket, movement_id)],
            });
        }
        let ticket =
            save_removal_with_redos(self.ticket_repository.as_ref(), &ticket, &records, &writes)
                .await?
                .unwrap_or(ticket);

        let labels = TicketLabels::load(&self.sources, actor.company_id(), &[&ticket]).await?;
        Ok(RevertScaleRemovalResponse {
            data: ticket,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use shared_kernel::events::TicketStockReversalRequested;

    use super::*;
    use crate::application::usecases::fixtures::{
        World, integration, linked_to, member, nota, nothing_linked, owner,
    };
    use crate::enterprise::value_objects::residue::{ResidueAnswer, TicketResidue};
    use crate::enterprise::value_objects::scale_review::{RemovalOutcome, ScaleRemovalStatus};
    use crate::enterprise::value_objects::stock_status::StockStatus;

    fn usecase(world: &World) -> RevertScaleRemovalUseCase {
        RevertScaleRemovalUseCase::new(world.store.clone(), world.sources(), nothing_linked())
    }

    fn revert(id: Uuid, reason: Option<&str>) -> RevertScaleRemovalRequest {
        RevertScaleRemovalRequest {
            id,
            reason: reason.map(str::to_string),
            note: None,
            redo_ticket_id: None,
        }
    }

    async fn deleted_in(status: StockStatus) -> (World, Ticket) {
        let world = World::new().linked();
        let ticket = world.ticket_in(status).await;
        world.detect_removal(ticket.id());
        let ticket = world.store.ticket(ticket.id()).unwrap();
        (world, ticket)
    }

    fn removal_status(world: &World, id: Uuid) -> ScaleRemovalStatus {
        world
            .store
            .ticket(id)
            .unwrap()
            .pending_scale_removal()
            .unwrap()
            .status()
    }

    fn rule(result: Result<RevertScaleRemovalResponse, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
            Err(other) => panic!("expected a rule, got {other:?}"),
            Ok(_) => panic!("expected a rule, got Ok"),
        }
    }

    #[tokio::test]
    async fn a_posted_ticket_asks_the_stock_to_reverse_and_waits_reverting() {
        let (world, ticket) = deleted_in(StockStatus::Posted).await;
        let movement_id = ticket.stock().movement_id().unwrap();
        let person = member(world.company_id, &["ticket:update"]);

        let reverted = usecase(&world)
            .handle(&person, revert(ticket.id(), Some("duplicate")))
            .await
            .unwrap()
            .data;

        assert_eq!(reverted.stock().status(), StockStatus::ReversalRequested);
        let removal = reverted.pending_scale_removal().unwrap();
        assert_eq!(removal.status(), ScaleRemovalStatus::Reverting);
        assert_eq!(removal.resolved_by_user_id(), person.user_id());
        assert_eq!(
            world.store.published::<TicketStockReversalRequested>(),
            [TicketStockReversalRequested {
                residue_movement_id: None,
                ticket_id: ticket.id(),
                company_id: world.company_id,
                movement_id,
            }]
        );
        assert_eq!(
            world
                .store
                .actions()
                .iter()
                .map(|action| action.action.as_str())
                .collect::<Vec<_>>(),
            [
                "weighing.ticket.scale_removal_reason_set",
                "weighing.ticket.scale_removal_reverted_by_user",
                "weighing.ticket.revert"
            ]
        );
        let revert = &world.store.actions()[2];
        assert_eq!(revert.before.as_ref().unwrap()["stock_status"], "posted");
        assert_eq!(
            revert.after.as_ref().unwrap()["stock_status"],
            "reversal_requested"
        );
    }

    fn on_a_nota(world: &World, ticket: &Ticket) -> RevertScaleRemovalUseCase {
        RevertScaleRemovalUseCase::new(
            world.store.clone(),
            world.sources(),
            linked_to(ticket, nota("1234")),
        )
    }

    #[tokio::test]
    async fn a_linked_ticket_deleted_at_the_scale_leaves_the_stock_only_by_who_may_undo_it() {
        let (world, ticket) = deleted_in(StockStatus::Posted).await;
        let usecase = on_a_nota(&world, &ticket);

        assert!(matches!(
            usecase
                .handle(
                    &member(world.company_id, &["ticket:update"]),
                    revert(ticket.id(), Some("test"))
                )
                .await,
            Err(UseCaseError::ForbiddenBecause { .. })
        ));
        assert_eq!(world.store.ticket(ticket.id()).unwrap(), ticket);
        assert!(world.store.events().is_empty());
        assert!(world.store.actions().is_empty());

        usecase
            .handle(
                &member(world.company_id, &["ticket:update", "linked_ticket:manage"]),
                revert(ticket.id(), Some("test")),
            )
            .await
            .unwrap();

        assert_eq!(
            removal_status(&world, ticket.id()),
            ScaleRemovalStatus::Reverting
        );
        assert_eq!(
            world.store.actions()[2].after.as_ref().unwrap()["links"],
            serde_json::json!([{ "kind": "nfe", "number": "1234" }])
        );
    }

    #[tokio::test]
    async fn a_linked_ticket_out_of_the_stock_is_excluded_by_who_changes_tickets() {
        let (world, ticket) = deleted_in(StockStatus::Reverted).await;

        on_a_nota(&world, &ticket)
            .handle(
                &member(world.company_id, &["ticket:update"]),
                revert(ticket.id(), Some("test")),
            )
            .await
            .unwrap();

        assert_eq!(
            removal_status(&world, ticket.id()),
            ScaleRemovalStatus::Excluded
        );
    }

    #[tokio::test]
    async fn undoing_a_load_deleted_at_the_scale_takes_its_residue_back_too() {
        let (world, ticket) = deleted_in(StockStatus::Posted).await;
        let residue = TicketResidue::new(Uuid::now_v7(), Uuid::now_v7(), 600_000).unwrap();
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_residue(Some(ResidueAnswer::Recorded(residue)));
        });

        usecase(&world)
            .handle(&owner(world.company_id), revert(ticket.id(), Some("test")))
            .await
            .unwrap();

        assert_eq!(
            world.store.published::<TicketStockReversalRequested>()[0].residue_movement_id,
            Some(residue.movement_id())
        );
    }

    #[tokio::test]
    async fn a_ticket_deleted_before_reaching_the_stock_is_excluded_without_a_reversal() {
        for (status, outcome) in [
            (StockStatus::Rejected, RemovalOutcome::NotInStock),
            (StockStatus::Reverted, RemovalOutcome::AlreadyReversed),
        ] {
            let (world, ticket) = deleted_in(status).await;

            usecase(&world)
                .handle(&owner(world.company_id), revert(ticket.id(), Some("test")))
                .await
                .unwrap();

            assert_eq!(
                removal_status(&world, ticket.id()),
                ScaleRemovalStatus::Excluded
            );
            assert!(world.store.events().is_empty());
            let stored = world.store.ticket(ticket.id()).unwrap();
            assert_eq!(stored.stock().status(), status);
            assert!(stored.held_by_scale_removal());
            assert_eq!(stored.pending_scale_removal().unwrap().outcome(), outcome);
        }
    }

    #[tokio::test]
    async fn a_reversal_already_asked_only_moves_the_episode_to_reverting() {
        let (world, ticket) = deleted_in(StockStatus::ReversalRequested).await;

        usecase(&world)
            .handle(&owner(world.company_id), revert(ticket.id(), Some("test")))
            .await
            .unwrap();

        assert_eq!(
            removal_status(&world, ticket.id()),
            ScaleRemovalStatus::Reverting
        );
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_ticket_still_waiting_for_the_stock_is_refused() {
        let (world, ticket) = deleted_in(StockStatus::Requested).await;

        assert_eq!(
            rule(
                usecase(&world)
                    .handle(&owner(world.company_id), revert(ticket.id(), Some("test")))
                    .await
            ),
            "ticket_not_posted"
        );
        assert_eq!(
            removal_status(&world, ticket.id()),
            ScaleRemovalStatus::InReview
        );
    }

    #[tokio::test]
    async fn reverting_without_a_reason_is_refused_and_changes_nothing() {
        let (world, ticket) = deleted_in(StockStatus::Posted).await;

        assert_eq!(
            rule(
                usecase(&world)
                    .handle(&owner(world.company_id), revert(ticket.id(), None))
                    .await
            ),
            "scale_removal_reason_required"
        );
        let stored = world.store.ticket(ticket.id()).unwrap();
        assert_eq!(stored.stock().status(), StockStatus::Posted);
        assert!(world.store.events().is_empty());
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn an_episode_already_decided_is_not_reverted_again() {
        let (world, ticket) = deleted_in(StockStatus::Reverted).await;
        usecase(&world)
            .handle(&owner(world.company_id), revert(ticket.id(), Some("test")))
            .await
            .unwrap();

        assert_eq!(
            rule(
                usecase(&world)
                    .handle(&owner(world.company_id), revert(ticket.id(), None))
                    .await
            ),
            "scale_removal_not_in_review"
        );
    }

    #[tokio::test]
    async fn only_a_user_with_ticket_update_in_the_company_reverts() {
        let (world, ticket) = deleted_in(StockStatus::Posted).await;

        for actor in [
            member(world.company_id, &["ticket:read"]),
            integration(world.company_id, &["ticket:update"]),
        ] {
            assert!(matches!(
                usecase(&world)
                    .handle(&actor, revert(ticket.id(), Some("test")))
                    .await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
        assert!(matches!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), revert(ticket.id(), Some("test")))
                .await,
            Err(UseCaseError::NotFound("ticket"))
        ));
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_ticket_awaiting_links_or_skipped_is_excluded_as_not_in_stock() {
        for skipped in [false, true] {
            let world = World::new();
            let ticket = world.import(&owner(world.company_id)).await;
            assert_eq!(ticket.stock().status(), StockStatus::AwaitingLinks);
            if skipped {
                world
                    .store
                    .update_ticket(ticket.id(), |ticket| ticket.skip_awaiting_links());
            }
            let status = world.store.ticket(ticket.id()).unwrap().stock().status();
            world.detect_removal(ticket.id());

            usecase(&world)
                .handle(&owner(world.company_id), revert(ticket.id(), Some("test")))
                .await
                .unwrap();

            let stored = world.store.ticket(ticket.id()).unwrap();
            assert_eq!(stored.stock().status(), status);
            let removal = stored.pending_scale_removal().unwrap();
            assert_eq!(removal.status(), ScaleRemovalStatus::Excluded);
            assert_eq!(removal.outcome(), RemovalOutcome::NotInStock);
            assert!(world.store.events().is_empty());
        }
    }
}
