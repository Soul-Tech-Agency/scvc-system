use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{current, find_with_links};
use crate::application::repositories::TicketRepository;
use crate::application::usecases::{reversal_requested, stock_snapshot, ticket_action};
use crate::enterprise::entities::Ticket;

pub(crate) struct RevertTicketRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct RevertTicketResponse {
    pub(crate) data: Ticket,
}

pub(crate) struct RevertTicketUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
}

impl RevertTicketUseCase {
    pub(crate) fn new(ticket_repository: Arc<dyn TicketRepository>) -> Self {
        Self { ticket_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RevertTicketRequest,
    ) -> Result<RevertTicketResponse, UseCaseError> {
        actor.require("ticket:update")?;

        let (mut ticket, links) =
            find_with_links(&self.ticket_repository, actor, request.id).await?;
        let expected = ticket.stock().status;
        let before = stock_snapshot(&ticket);
        let movement_id = ticket.revert()?;

        let action = ticket_action(actor, "revert", &ticket, &links)
            .before(before)
            .after(stock_snapshot(&ticket));
        let events = [reversal_requested(actor, &ticket, movement_id)];
        if !self
            .ticket_repository
            .save_stock(&ticket, expected, &action, &events, None)
            .await?
        {
            ticket = current(&self.ticket_repository, actor, request.id).await?;
        }

        Ok(RevertTicketResponse { data: ticket })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::TicketStockReversalRequested;

    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{is_forbidden, owner, restricted, rule_code};
    use crate::enterprise::entities::StockResult;
    use crate::enterprise::entities::ticket::tests::{fields, links, ticket};
    use crate::enterprise::value_objects::StockStatus;

    #[tokio::test]
    async fn reverts_a_posted_ticket_once() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let movement = Uuid::now_v7();
        let mut posted = ticket(fields(company, Uuid::now_v7()));
        posted.enter_stock(&links(Some(Uuid::now_v7()), Some(Uuid::now_v7())));
        posted.apply(StockResult::Posted(movement));
        fake.add_ticket(posted.clone());
        let usecase = RevertTicketUseCase::new(fake.clone());

        let reverted = usecase
            .handle(
                &restricted(company, &["ticket:update"]),
                RevertTicketRequest { id: posted.id() },
            )
            .await
            .unwrap()
            .data;
        let again = usecase
            .handle(&owner(company), RevertTicketRequest { id: posted.id() })
            .await;
        let forbidden = usecase
            .handle(
                &restricted(company, &["ticket:delete"]),
                RevertTicketRequest { id: posted.id() },
            )
            .await;

        assert_eq!(reverted.stock().status, StockStatus::ReversalRequested);
        let event: TicketStockReversalRequested = fake.events()[0].decode().unwrap();
        assert_eq!(event.movement_id, movement);
        assert_eq!(rule_code(&again), Some("ticket_not_posted"));
        assert!(is_forbidden(&forbidden));
        assert_eq!(fake.events().len(), 1);
    }

    #[tokio::test]
    async fn another_writer_first_means_no_event_and_the_current_ticket() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let mut posted = ticket(fields(company, Uuid::now_v7()));
        posted.enter_stock(&links(Some(Uuid::now_v7()), Some(Uuid::now_v7())));
        posted.apply(StockResult::Posted(Uuid::now_v7()));
        fake.add_ticket(posted.clone());
        let mut moved = posted.clone();
        moved.revert().unwrap();
        let actor = owner(company);

        let saved = fake
            .save_stock(
                &posted,
                StockStatus::Requested,
                &shared_kernel::events::ActionPerformed::new(&actor, "x", "ticket", posted.id()),
                &[],
                None,
            )
            .await
            .unwrap();
        fake.set_status(posted.id(), |t| *t = moved.clone());
        let result = RevertTicketUseCase::new(fake.clone())
            .handle(&actor, RevertTicketRequest { id: posted.id() })
            .await;

        assert!(!saved);
        assert_eq!(rule_code(&result), Some("ticket_not_posted"));
        assert!(fake.events().is_empty());
    }
}
