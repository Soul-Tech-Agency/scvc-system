use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::find_with_links;
use crate::application::repositories::TicketRepository;
use crate::application::usecases::{
    accepted, ticket_action, ticket_personal_fields, ticket_snapshot,
};
use crate::enterprise::entities::Ticket;

pub(crate) struct RemoveTicketRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct RemoveTicketResponse {
    pub(crate) data: Ticket,
}

pub(crate) struct RemoveTicketUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
}

impl RemoveTicketUseCase {
    pub(crate) fn new(ticket_repository: Arc<dyn TicketRepository>) -> Self {
        Self { ticket_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RemoveTicketRequest,
    ) -> Result<RemoveTicketResponse, UseCaseError> {
        actor.require("ticket:delete")?;

        let (mut ticket, links) =
            find_with_links(&self.ticket_repository, actor, request.id).await?;
        let before = ticket_snapshot(&ticket);
        ticket.remove()?;

        let action = ticket_action(actor, "remove", &ticket, &links)
            .before(before)
            .after(ticket_snapshot(&ticket))
            .personal_fields(ticket_personal_fields(&ticket));
        accepted(self.ticket_repository.remove(&ticket, &action).await?)?;

        Ok(RemoveTicketResponse { data: ticket })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{
        is_forbidden, not_found, owner, restricted, rule_code,
    };
    use crate::enterprise::entities::ticket::tests::{fields, links, ticket};

    #[tokio::test]
    async fn removes_a_ticket_out_of_the_stock_once() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let saved = fake.add_ticket(ticket(fields(company, Uuid::now_v7())));
        let usecase = RemoveTicketUseCase::new(fake.clone());
        let actor = restricted(company, &["ticket:delete"]);

        let removed = usecase
            .handle(&actor, RemoveTicketRequest { id: saved.id() })
            .await
            .unwrap()
            .data;
        let again = usecase
            .handle(&actor, RemoveTicketRequest { id: saved.id() })
            .await;

        assert!(removed.deleted_at().is_some());
        assert_eq!(fake.ticket(saved.id()), Some(removed));
        assert_eq!(not_found(&again), Some("ticket"));
        assert_eq!(fake.actions()[0].action, "weighing.ticket.remove");
    }

    #[tokio::test]
    async fn refuses_a_ticket_in_the_stock_and_a_missing_permission() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let mut requested = ticket(fields(company, Uuid::now_v7()));
        requested.enter_stock(&links(Some(Uuid::now_v7()), Some(Uuid::now_v7())));
        fake.add_ticket(requested.clone());
        let usecase = RemoveTicketUseCase::new(fake.clone());

        let in_stock = usecase
            .handle(&owner(company), RemoveTicketRequest { id: requested.id() })
            .await;
        let forbidden = usecase
            .handle(
                &restricted(company, &["ticket:update"]),
                RemoveTicketRequest { id: requested.id() },
            )
            .await;

        assert_eq!(rule_code(&in_stock), Some("ticket_in_stock"));
        assert!(is_forbidden(&forbidden));
        assert!(fake.actions().is_empty());
    }
}
