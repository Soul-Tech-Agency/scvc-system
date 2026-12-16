use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, EventEnvelope, TicketStockReversalRequested};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TicketLabels, TicketSources, ensure_no_live_encontro, stock_json};
use crate::application::ports::encontro_directory::EncontroDirectory;
use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::enterprise::entities::ticket::Ticket;

pub struct RevertTicketRequest {
    pub id: Uuid,
}

pub struct RevertTicketResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

pub struct RevertTicketUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
    encontros: Arc<dyn EncontroDirectory>,
}

impl RevertTicketUseCase {
    pub fn new(
        ticket_repository: Arc<dyn TicketRepository>,
        sources: TicketSources,
        encontros: Arc<dyn EncontroDirectory>,
    ) -> Self {
        Self {
            ticket_repository,
            sources,
            encontros,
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
        ticket.ensure_not_held_by_scale_removal()?;
        let before = stock_json(&ticket);
        let movement_id = ticket.revert()?;
        ensure_no_live_encontro(
            self.encontros.as_ref(),
            actor.company_id(),
            Some(movement_id),
        )
        .await?;
        let event = EventEnvelope::new(
            actor,
            &TicketStockReversalRequested {
                ticket_id: ticket.id(),
                company_id: ticket.company_id(),
                movement_id,
            },
        );
        let action = ActionPerformed::new(actor, "weighing.ticket.revert", "ticket", ticket.id())
            .before(before)
            .after(stock_json(&ticket));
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

    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};
    use crate::enterprise::value_objects::stock_status::StockStatus;

    fn usecase(world: &World) -> RevertTicketUseCase {
        RevertTicketUseCase::new(
            world.store.clone(),
            world.sources(),
            crate::application::usecases::fixtures::no_encontros(),
        )
    }

    #[tokio::test]
    async fn a_posted_ticket_asks_the_stock_to_reverse_its_movement() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        let movement_id = ticket.stock().movement_id().unwrap();

        let reverted = usecase(&world)
            .handle(
                &member(world.company_id, &["ticket:update"]),
                RevertTicketRequest { id: ticket.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(reverted.stock().status(), StockStatus::ReversalRequested);
        let requested = world.store.published::<TicketStockReversalRequested>();
        assert_eq!(
            requested,
            [TicketStockReversalRequested {
                ticket_id: ticket.id(),
                company_id: world.company_id,
                movement_id,
            }]
        );
        assert_eq!(world.store.actions()[0].action, "weighing.ticket.revert");
    }

    #[tokio::test]
    async fn a_ticket_whose_operation_has_a_live_encontro_is_not_reverted() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        let encontros =
            crate::application::ports::fakes::encontro_directory::FakeEncontroDirectory::default();
        encontros.add(world.company_id, ticket.stock().movement_id().unwrap());
        encontros.add(uuid::Uuid::now_v7(), uuid::Uuid::now_v7());

        let refused = RevertTicketUseCase::new(
            world.store.clone(),
            world.sources(),
            std::sync::Arc::new(encontros),
        )
        .handle(
            &owner(world.company_id),
            RevertTicketRequest { id: ticket.id() },
        )
        .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Rule { code: "operation_has_encontro", ref message }))
                if message == "Estorne o encontro de contas antes."
        ));
        assert_eq!(world.store.ticket(ticket.id()).unwrap(), ticket);
        assert!(world.store.actions().is_empty());
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_failing_encontro_read_answers_the_error_and_writes_nothing() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        let encontros =
            crate::application::ports::fakes::encontro_directory::FakeEncontroDirectory::default();
        encontros.fail();

        let refused = RevertTicketUseCase::new(
            world.store.clone(),
            world.sources(),
            std::sync::Arc::new(encontros),
        )
        .handle(
            &owner(world.company_id),
            RevertTicketRequest { id: ticket.id() },
        )
        .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Gateway {
                service: "finance",
                ..
            })
        ));
        assert_eq!(world.store.ticket(ticket.id()).unwrap(), ticket);
        assert!(world.store.actions().is_empty());
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn an_encontro_of_another_company_never_blocks_the_revert() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        let encontros =
            crate::application::ports::fakes::encontro_directory::FakeEncontroDirectory::default();
        encontros.add(uuid::Uuid::now_v7(), ticket.stock().movement_id().unwrap());

        let reverted = RevertTicketUseCase::new(
            world.store.clone(),
            world.sources(),
            std::sync::Arc::new(encontros),
        )
        .handle(
            &owner(world.company_id),
            RevertTicketRequest { id: ticket.id() },
        )
        .await
        .unwrap()
        .data;

        assert_eq!(reverted.stock().status(), StockStatus::ReversalRequested);
    }

    #[tokio::test]
    async fn only_a_posted_ticket_is_reverted() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Requested).await;

        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(world.company_id),
                    RevertTicketRequest { id: ticket.id() }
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
                    RevertTicketRequest { id: ticket.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("ticket:update"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    RevertTicketRequest { id: ticket.id() }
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
                    RevertTicketRequest { id: ticket.id() }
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
