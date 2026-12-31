use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::linked_undo::LinkedUndo;
use super::{
    TicketAliasMap, TicketLabels, TicketSources, ensure_covers_no_ticket, reversal_requested,
    stock_json, undone_json,
};
use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::reason::Reason;

pub struct RevertTicketRequest {
    pub id: Uuid,
    pub reason: String,
}

pub struct RevertTicketResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

pub struct RevertTicketUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
    linked_undo: LinkedUndo,
}

impl RevertTicketUseCase {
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
        request: RevertTicketRequest,
    ) -> Result<RevertTicketResponse, UseCaseError> {
        actor.require("ticket:update")?;

        let mut ticket = self
            .ticket_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        let reason = Reason::of_mark(&request.reason)?;
        ticket.ensure_not_held_by_scale_removal()?;
        ensure_covers_no_ticket(self.ticket_repository.as_ref(), &ticket).await?;
        let before = stock_json(&ticket);
        let movement_id = ticket.revert()?;
        let links = self.linked_undo.check(actor, ticket.id()).await?;
        let event = reversal_requested(actor, &ticket, movement_id);
        let mut after = undone_json(&ticket, &links);
        after["undo_reason"] = json!(reason.as_str());
        let aliases =
            TicketAliasMap::load(&self.sources.aliases, actor.company_id(), &[&ticket]).await?;
        let action = ActionPerformed::new(actor, "weighing.ticket.revert", "ticket", ticket.id())
            .before(before)
            .after(after)
            .personal_fields(["/undo_reason"])
            .subject_ids(aliases.partner_ids(&ticket));
        self.ticket_repository
            .save(&ticket, &action, &[event])
            .await?;

        let labels = TicketLabels::load(&self.sources, actor.company_id(), &[&ticket]).await?;
        Ok(RevertTicketResponse {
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
        World, linked_to, member, nota, nothing_linked, owner,
    };
    use crate::enterprise::value_objects::residue::{ResidueAnswer, TicketResidue};
    use crate::enterprise::value_objects::stock_status::StockStatus;

    fn usecase(world: &World) -> RevertTicketUseCase {
        RevertTicketUseCase::new(world.store.clone(), world.sources(), nothing_linked())
    }

    #[tokio::test]
    async fn a_posted_ticket_asks_the_stock_to_reverse_its_movement() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        let movement_id = ticket.stock().movement_id().unwrap();

        let reverted = usecase(&world)
            .handle(
                &member(world.company_id, &["ticket:update"]),
                RevertTicketRequest {
                    id: ticket.id(),
                    reason: "Peso errado".to_string(),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(reverted.stock().status(), StockStatus::ReversalRequested);
        let requested = world.store.published::<TicketStockReversalRequested>();
        assert_eq!(
            requested,
            [TicketStockReversalRequested {
                residue_movement_id: None,
                ticket_id: ticket.id(),
                company_id: world.company_id,
                movement_id,
            }]
        );
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "weighing.ticket.revert");
        assert_eq!(action.after.as_ref().unwrap()["undo_reason"], "Peso errado");
        assert_eq!(action.personal_fields, ["/undo_reason"]);
        assert_eq!(action.subject_ids, [world.magno]);
    }

    #[tokio::test]
    async fn a_linked_ticket_is_undone_only_by_who_may_and_the_history_says_what_was_linked() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        let usecase = RevertTicketUseCase::new(
            world.store.clone(),
            world.sources(),
            linked_to(&ticket, nota("1234")),
        );
        let request = || RevertTicketRequest {
            id: ticket.id(),
            reason: "Peso errado".to_string(),
        };

        assert!(matches!(
            usecase
                .handle(&member(world.company_id, &["ticket:update"]), request())
                .await,
            Err(UseCaseError::ForbiddenBecause { .. })
        ));
        assert_eq!(world.store.ticket(ticket.id()).unwrap(), ticket);
        assert!(world.store.events().is_empty());
        assert!(world.store.actions().is_empty());

        usecase
            .handle(
                &member(world.company_id, &["ticket:update", "linked_ticket:manage"]),
                request(),
            )
            .await
            .unwrap();

        assert_eq!(
            world
                .store
                .published::<TicketStockReversalRequested>()
                .len(),
            1
        );
        let after = world.store.actions()[0].after.clone().unwrap();
        assert_eq!(after["links"], json!([{ "kind": "nfe", "number": "1234" }]));
        assert_eq!(after["undo_reason"], "Peso errado");
    }

    #[tokio::test]
    async fn undoing_a_load_asks_the_stock_to_take_its_residue_back() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        let residue = TicketResidue::new(Uuid::now_v7(), Uuid::now_v7(), 600_000).unwrap();
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_residue(Some(ResidueAnswer::Recorded(residue)));
        });

        usecase(&world)
            .handle(
                &member(world.company_id, &["ticket:update"]),
                RevertTicketRequest {
                    id: ticket.id(),
                    reason: "Peso errado".to_string(),
                },
            )
            .await
            .unwrap();

        assert_eq!(
            world.store.published::<TicketStockReversalRequested>()[0].residue_movement_id,
            Some(residue.movement_id())
        );
    }

    #[tokio::test]
    async fn an_undo_without_a_reason_is_refused_and_the_ticket_stays_posted() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;

        for reason in ["", "  ", "ab"] {
            assert!(matches!(
                usecase(&world)
                    .handle(
                        &owner(world.company_id),
                        RevertTicketRequest {
                            id: ticket.id(),
                            reason: reason.to_string(),
                        }
                    )
                    .await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "reason",
                    ..
                }))
            ));
        }
        assert_eq!(
            world.store.ticket(ticket.id()).unwrap().stock().status(),
            StockStatus::Posted
        );
        assert!(world.store.events().is_empty());
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn only_a_posted_ticket_is_reverted() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Requested).await;

        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(world.company_id),
                    RevertTicketRequest {
                        id: ticket.id(),
                        reason: "Peso errado".to_string(),
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "ticket_not_posted",
                ..
            }))
        ));
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn requires_ticket_update_in_the_active_company() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["ticket:read"]),
                    RevertTicketRequest {
                        id: ticket.id(),
                        reason: "Peso errado".to_string(),
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("ticket:update"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    RevertTicketRequest {
                        id: ticket.id(),
                        reason: "Peso errado".to_string(),
                    }
                )
                .await,
            Err(UseCaseError::NotFound("ticket"))
        ));
    }

    #[tokio::test]
    async fn a_ticket_deleted_at_the_scale_is_reverted_only_through_its_review() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        world.detect_removal(ticket.id());

        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(world.company_id),
                    RevertTicketRequest {
                        id: ticket.id(),
                        reason: "Peso errado".to_string(),
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "ticket_removed_at_scale",
                ..
            }))
        ));
        assert_eq!(
            world.store.ticket(ticket.id()).unwrap().stock().status(),
            StockStatus::Posted
        );
        assert!(world.store.events().is_empty());
        assert!(world.store.actions().is_empty());
    }
}
