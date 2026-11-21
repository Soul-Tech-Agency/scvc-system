use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::current;
use crate::application::repositories::TicketRepository;
use crate::enterprise::entities::Ticket;

pub(crate) struct GetTicketRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetTicketResponse {
    pub(crate) data: Ticket,
}

pub(crate) struct GetTicketUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
}

impl GetTicketUseCase {
    pub(crate) fn new(ticket_repository: Arc<dyn TicketRepository>) -> Self {
        Self { ticket_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetTicketRequest,
    ) -> Result<GetTicketResponse, UseCaseError> {
        actor.require("ticket:read")?;

        let ticket = current(&self.ticket_repository, actor, request.id).await?;

        Ok(GetTicketResponse { data: ticket })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{is_forbidden, not_found, restricted};
    use crate::enterprise::entities::ticket::tests::{fields, ticket};

    #[tokio::test]
    async fn gets_a_ticket_not_removed_of_the_company() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let saved = fake.add_ticket(ticket(fields(company, Uuid::now_v7())));
        let mut removed = ticket(fields(company, Uuid::now_v7()));
        removed.remove().unwrap();
        fake.add_ticket(removed.clone());
        let usecase = GetTicketUseCase::new(fake);
        let reader = restricted(company, &["ticket:read"]);

        let found = usecase
            .handle(&reader, GetTicketRequest { id: saved.id() })
            .await
            .unwrap();
        let gone = usecase
            .handle(&reader, GetTicketRequest { id: removed.id() })
            .await;
        let other = usecase
            .handle(
                &restricted(Uuid::now_v7(), &["ticket:read"]),
                GetTicketRequest { id: saved.id() },
            )
            .await;
        let forbidden = usecase
            .handle(
                &restricted(company, &["ticket:create"]),
                GetTicketRequest { id: saved.id() },
            )
            .await;

        assert_eq!(found.data, saved);
        assert_eq!(not_found(&gone), Some("ticket"));
        assert_eq!(not_found(&other), Some("ticket"));
        assert!(is_forbidden(&forbidden));
    }
}
