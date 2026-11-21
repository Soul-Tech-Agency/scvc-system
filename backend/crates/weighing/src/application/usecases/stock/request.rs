use std::sync::Arc;

use shared_kernel::{Actor, Caller, UseCaseError};

use crate::application::repositories::TicketRepository;
use crate::application::usecases::{
    require_system, stock_requested, stock_snapshot, ticket_action,
};
use crate::enterprise::value_objects::StockStatus;

const BATCH_SIZE: i64 = 500;

pub struct RequestTicketStockRequest;

pub struct RequestTicketStockResponse {
    pub requested: u64,
}

pub struct RequestTicketStockUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
}

impl RequestTicketStockUseCase {
    pub(crate) fn new(ticket_repository: Arc<dyn TicketRepository>) -> Self {
        Self { ticket_repository }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: RequestTicketStockRequest,
    ) -> Result<RequestTicketStockResponse, UseCaseError> {
        require_system(caller)?;

        let mut requested = 0;
        for (company_id, ticket_id) in self.ticket_repository.ready_for_stock(BATCH_SIZE).await? {
            let actor = Actor::system(caller.request_id(), company_id);
            match self.request(&actor, ticket_id).await {
                Ok(true) => requested += 1,
                Ok(false) => {}
                Err(error) => {
                    tracing::error!(%ticket_id, error = %error, "failed to request the ticket stock")
                }
            }
        }

        Ok(RequestTicketStockResponse { requested })
    }

    async fn request(&self, actor: &Actor, ticket_id: uuid::Uuid) -> Result<bool, UseCaseError> {
        let Some((mut ticket, links)) = self
            .ticket_repository
            .find_with_links(actor.company_id(), ticket_id)
            .await?
        else {
            return Ok(false);
        };
        let before = stock_snapshot(&ticket);
        let Some(request) = ticket.request_stock(&links) else {
            return Ok(false);
        };
        let action = ticket_action(actor, "request_stock", &ticket, &links)
            .before(before)
            .after(stock_snapshot(&ticket));
        let events = [stock_requested(actor, &ticket, &request)];
        Ok(self
            .ticket_repository
            .save_stock(&ticket, StockStatus::AwaitingLinks, &action, &events, None)
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::events::TicketStockRequested;
    use shared_kernel::value_objects::PartnerType;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{is_forbidden, owner};
    use crate::application::usecases::ticket::register::RegisterTicketUseCase;
    use crate::application::usecases::ticket::register::tests::request;
    use crate::enterprise::entities::scale::tests::scale;

    #[tokio::test]
    async fn requests_tickets_whose_links_are_now_complete_oldest_first() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = fake.add_scale(scale(company));
        let register = RegisterTicketUseCase::new(fake.clone());
        let mut late = request(scale.id(), "late");
        late.second_weighing_at += Duration::hours(1);
        let late = register.handle(&owner(company), late).await.unwrap().data;
        let early = register
            .handle(&owner(company), request(scale.id(), "early"))
            .await
            .unwrap()
            .data;
        let usecase = RequestTicketStockUseCase::new(fake.clone());

        let none = usecase
            .handle(&Caller::system(None), RequestTicketStockRequest)
            .await
            .unwrap();
        fake.link_product("12", Some(Uuid::now_v7()));
        fake.link_participant(PartnerType::Producer, None, true);
        let done = usecase
            .handle(&Caller::system(None), RequestTicketStockRequest)
            .await
            .unwrap();
        let again = usecase
            .handle(&Caller::system(None), RequestTicketStockRequest)
            .await
            .unwrap();

        assert_eq!((none.requested, done.requested, again.requested), (0, 2, 0));
        let events: Vec<TicketStockRequested> =
            fake.events().iter().map(|e| e.decode().unwrap()).collect();
        assert_eq!(events[0].ticket_id, early.id());
        assert_eq!(events[1].ticket_id, late.id());
        assert_eq!(events[0].owner_id, None);
        assert_eq!(
            fake.actions().last().unwrap().action,
            "weighing.ticket.request_stock"
        );
        assert_eq!(fake.actions().last().unwrap().company_id, Some(company));
    }

    #[tokio::test]
    async fn ignores_removed_tickets_and_only_the_system_runs_it() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = fake.add_scale(scale(company));
        let ticket = RegisterTicketUseCase::new(fake.clone())
            .handle(&owner(company), request(scale.id(), "1"))
            .await
            .unwrap()
            .data;
        fake.set_status(ticket.id(), |t| t.remove().unwrap());
        fake.link_product("12", Some(Uuid::now_v7()));
        fake.link_participant(PartnerType::Producer, Some(Uuid::now_v7()), false);
        let usecase = RequestTicketStockUseCase::new(fake.clone());

        let done = usecase
            .handle(&Caller::system(None), RequestTicketStockRequest)
            .await
            .unwrap();
        let user = usecase
            .handle(owner(company).caller(), RequestTicketStockRequest)
            .await;

        assert_eq!(done.requested, 0);
        assert!(is_forbidden(&user));
    }
}
