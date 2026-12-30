use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    MARK_REASON, TicketAliasMap, TicketLabels, TicketSources, ensure_covers_no_ticket, mark_json,
    personal_fields, ticket_json,
};
use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::enterprise::entities::ticket::Ticket;

pub struct RemoveTicketRequest {
    pub id: Uuid,
}

pub struct RemoveTicketResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

pub struct RemoveTicketUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

impl RemoveTicketUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveTicketRequest,
    ) -> Result<RemoveTicketResponse, UseCaseError> {
        actor.require("ticket:delete")?;

        let mut ticket = self
            .ticket_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        ensure_covers_no_ticket(self.ticket_repository.as_ref(), &ticket).await?;
        let mut before = ticket_json(&ticket);
        let mut personal = personal_fields(&[&ticket]);
        if ticket.stock().do_not_post() {
            before["do_not_post"] = mark_json(&ticket);
            personal.push(MARK_REASON.to_string());
        }
        ticket.remove()?;
        let aliases =
            TicketAliasMap::load(&self.sources.aliases, actor.company_id(), &[&ticket]).await?;
        let action = ActionPerformed::new(actor, "weighing.ticket.remove", "ticket", ticket.id())
            .before(before)
            .after(ticket_json(&ticket))
            .personal_fields(personal)
            .subject_ids(aliases.partner_ids(&ticket));
        self.ticket_repository.save(&ticket, &action, &[]).await?;

        let labels = TicketLabels::load(&self.sources, actor.company_id(), &[&ticket]).await?;
        Ok(RemoveTicketResponse {
            data: ticket,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};
    use crate::enterprise::value_objects::stock_status::StockStatus;

    fn usecase(world: &World) -> RemoveTicketUseCase {
        RemoveTicketUseCase::new(world.store.clone(), world.sources())
    }

    #[tokio::test]
    async fn removes_a_ticket_out_of_the_stock() {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;
        world.store.forget_writes();

        let removed = usecase(&world)
            .handle(
                &member(world.company_id, &["ticket:delete"]),
                RemoveTicketRequest { id: ticket.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(removed.is_removed());
        assert!(world.store.ticket(ticket.id()).unwrap().is_removed());
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "weighing.ticket.remove");
        assert!(action.after.as_ref().unwrap()["deleted_at"].is_string());
    }

    #[tokio::test]
    async fn a_ticket_in_the_stock_is_not_removed() {
        for status in [
            StockStatus::Requested,
            StockStatus::Posted,
            StockStatus::ReversalRequested,
        ] {
            let world = World::new().linked();
            let ticket = world.ticket_in(status).await;

            assert!(matches!(
                usecase(&world)
                    .handle(
                        &owner(world.company_id),
                        RemoveTicketRequest { id: ticket.id() }
                    )
                    .await,
                Err(UseCaseError::Domain(DomainError::Rule {
                    code: "ticket_in_stock",
                    ..
                }))
            ));
            assert!(!world.store.ticket(ticket.id()).unwrap().is_removed());
        }
    }

    #[tokio::test]
    async fn requires_ticket_delete_in_the_active_company() {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["ticket:update"]),
                    RemoveTicketRequest { id: ticket.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("ticket:delete"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    RemoveTicketRequest { id: ticket.id() }
                )
                .await,
            Err(UseCaseError::NotFound("ticket"))
        ));
    }

    #[tokio::test]
    async fn the_refusal_asks_for_the_reversal_and_only_tickets_out_of_the_stock_are_removed() {
        let world = World::new().linked();
        let posted = world.ticket_in(StockStatus::Posted).await;
        match usecase(&world)
            .handle(
                &owner(world.company_id),
                RemoveTicketRequest { id: posted.id() },
            )
            .await
        {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "ticket_in_stock");
                assert_eq!(
                    message,
                    "Desfaça o lançamento do ticket no estoque antes de removê-lo."
                );
            }
            other => panic!("expected ticket_in_stock, got {:?}", other.err()),
        }

        for status in [StockStatus::Rejected, StockStatus::Reverted] {
            let world = World::new().linked();
            let ticket = world.ticket_in(status).await;
            let removed = usecase(&world)
                .handle(
                    &owner(world.company_id),
                    RemoveTicketRequest { id: ticket.id() },
                )
                .await
                .unwrap();
            assert!(removed.data.is_removed(), "{status:?}");
            assert!(matches!(
                usecase(&world)
                    .handle(
                        &owner(world.company_id),
                        RemoveTicketRequest { id: ticket.id() }
                    )
                    .await,
                Err(UseCaseError::NotFound("ticket"))
            ));
        }
        let waiting = World::new();
        let mut third_party = waiting.request();
        third_party.third_party = true;
        let skipped = waiting.import_request(third_party).await;
        let mut other = waiting.request();
        other.external_id = "9002".to_string();
        let awaiting = waiting.import_request(other).await;
        for ticket in [skipped, awaiting] {
            assert!(
                usecase(&waiting)
                    .handle(
                        &owner(waiting.company_id),
                        RemoveTicketRequest { id: ticket.id() }
                    )
                    .await
                    .unwrap()
                    .data
                    .is_removed()
            );
        }
    }
}
