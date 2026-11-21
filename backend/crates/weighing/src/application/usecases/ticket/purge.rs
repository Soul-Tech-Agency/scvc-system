use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::TicketRepository;
use crate::application::usecases::{
    accepted, ticket_action, ticket_personal_fields, ticket_snapshot,
};
use crate::enterprise::entities::Ticket;

pub(crate) struct PurgeTicketRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct PurgeTicketResponse {
    pub(crate) data: Ticket,
}

pub(crate) struct PurgeTicketUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
}

impl PurgeTicketUseCase {
    pub(crate) fn new(ticket_repository: Arc<dyn TicketRepository>) -> Self {
        Self { ticket_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: PurgeTicketRequest,
    ) -> Result<PurgeTicketResponse, UseCaseError> {
        actor.require_owner()?;

        let (ticket, links) = self
            .ticket_repository
            .find_including_removed(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        ticket.ensure_removable()?;

        let action = ticket_action(actor, "purge", &ticket, &links)
            .before(ticket_snapshot(&ticket))
            .personal_fields(ticket_personal_fields(&ticket));
        accepted(self.ticket_repository.purge(&ticket, &action).await?)?;

        Ok(PurgeTicketResponse { data: ticket })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{is_forbidden, owner, restricted, rule_code};
    use crate::enterprise::entities::ticket::tests::{fields, links, ticket};

    #[tokio::test]
    async fn purges_a_removed_ticket() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let mut removed = ticket(fields(company, Uuid::now_v7()));
        removed.remove().unwrap();
        fake.add_ticket(removed.clone());

        let purged = PurgeTicketUseCase::new(fake.clone())
            .handle(&owner(company), PurgeTicketRequest { id: removed.id() })
            .await
            .unwrap()
            .data;

        assert_eq!(purged, removed);
        assert_eq!(fake.ticket(removed.id()), None);
        assert_eq!(fake.actions()[0].action, "weighing.ticket.purge");
    }

    #[tokio::test]
    async fn refuses_a_ticket_in_the_stock_and_anyone_but_the_owner() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let mut requested = ticket(fields(company, Uuid::now_v7()));
        requested.enter_stock(&links(Some(Uuid::now_v7()), Some(Uuid::now_v7())));
        fake.add_ticket(requested.clone());
        let usecase = PurgeTicketUseCase::new(fake.clone());

        let in_stock = usecase
            .handle(&owner(company), PurgeTicketRequest { id: requested.id() })
            .await;
        let forbidden = usecase
            .handle(
                &restricted(company, &["ticket:delete"]),
                PurgeTicketRequest { id: requested.id() },
            )
            .await;

        assert_eq!(rule_code(&in_stock), Some("ticket_in_stock"));
        assert!(is_forbidden(&forbidden));
        assert!(fake.ticket(requested.id()).is_some());
    }
}
