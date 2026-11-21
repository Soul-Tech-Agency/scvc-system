use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{current, find_with_links};
use crate::application::ports::harvest_catalog::HarvestCatalog;
use crate::application::repositories::TicketRepository;
use crate::application::usecases::{decision_events, stock_snapshot, ticket_action};
use crate::enterprise::entities::Ticket;

pub(crate) struct RepostTicketRequest {
    pub(crate) id: Uuid,
    pub(crate) harvest_id: Option<Uuid>,
}

pub(crate) struct RepostTicketResponse {
    pub(crate) data: Ticket,
}

pub(crate) struct RepostTicketUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    harvests: Arc<dyn HarvestCatalog>,
}

impl RepostTicketUseCase {
    pub(crate) fn new(
        ticket_repository: Arc<dyn TicketRepository>,
        harvests: Arc<dyn HarvestCatalog>,
    ) -> Self {
        Self {
            ticket_repository,
            harvests,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RepostTicketRequest,
    ) -> Result<RepostTicketResponse, UseCaseError> {
        actor.require("ticket:update")?;

        let (mut ticket, links) =
            find_with_links(&self.ticket_repository, actor, request.id).await?;
        let expected = ticket.stock().status;
        let before = stock_snapshot(&ticket);
        let decision = ticket.repost(request.harvest_id, &links)?;
        if let Some(harvest_id) = request.harvest_id
            && !self.harvests.exists(actor.company_id(), harvest_id).await?
        {
            return Err(UseCaseError::NotFound("harvest"));
        }

        let action = ticket_action(actor, "repost", &ticket, &links)
            .before(before)
            .after(stock_snapshot(&ticket));
        let events = decision_events(actor, &ticket, &decision);
        if !self
            .ticket_repository
            .save_stock(&ticket, expected, &action, &events, None)
            .await?
        {
            ticket = current(&self.ticket_repository, actor, request.id).await?;
        }

        Ok(RepostTicketResponse { data: ticket })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::TicketStockRequested;
    use shared_kernel::value_objects::PartnerType;

    use super::*;
    use crate::application::ports::fakes::FakePorts;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{
        is_forbidden, not_found, owner, restricted, rule_code,
    };
    use crate::application::usecases::ticket::register::RegisterTicketUseCase;
    use crate::application::usecases::ticket::register::tests::request;
    use crate::enterprise::entities::StockResult;
    use crate::enterprise::entities::scale::tests::scale;
    use crate::enterprise::value_objects::StockStatus;

    async fn rejected(fake: &Arc<FakeWeighing>, company: Uuid) -> Ticket {
        let scale = fake.add_scale(scale(company));
        fake.link_product("12", None);
        let ticket = RegisterTicketUseCase::new(fake.clone())
            .handle(&owner(company), request(scale.id(), "900"))
            .await
            .unwrap()
            .data;
        fake.link_product("12", Some(Uuid::now_v7()));
        fake.link_participant(PartnerType::Producer, Some(Uuid::now_v7()), false);
        fake.set_status(ticket.id(), |t| {
            t.request_stock(&crate::enterprise::entities::ticket::tests::links(
                Some(Uuid::now_v7()),
                Some(Uuid::now_v7()),
            ));
            t.apply(StockResult::Rejected("harvest_not_found".into()));
        });
        fake.ticket(ticket.id()).unwrap()
    }

    #[tokio::test]
    async fn reposts_a_rejected_ticket_with_the_chosen_harvest() {
        let (fake, ports) = (FakeWeighing::new(), FakePorts::new());
        let company = Uuid::now_v7();
        let ticket = rejected(&fake, company).await;
        let harvest = Uuid::now_v7();
        ports.add_harvest(company, harvest);

        let reposted = RepostTicketUseCase::new(fake.clone(), ports)
            .handle(
                &restricted(company, &["ticket:update"]),
                RepostTicketRequest {
                    id: ticket.id(),
                    harvest_id: Some(harvest),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(reposted.stock().status, StockStatus::Requested);
        assert_eq!(reposted.stock().rejection, None);
        let event: TicketStockRequested = fake.events()[0].decode().unwrap();
        assert_eq!(event.harvest_id, Some(harvest));
        assert_eq!(
            fake.actions().last().unwrap().action,
            "weighing.ticket.repost"
        );
    }

    #[tokio::test]
    async fn refuses_an_unknown_harvest_a_ticket_not_rejected_and_a_missing_permission() {
        let (fake, ports) = (FakeWeighing::new(), FakePorts::new());
        let company = Uuid::now_v7();
        let ticket = rejected(&fake, company).await;
        let usecase = RepostTicketUseCase::new(fake.clone(), ports);

        let harvest = usecase
            .handle(
                &owner(company),
                RepostTicketRequest {
                    id: ticket.id(),
                    harvest_id: Some(Uuid::now_v7()),
                },
            )
            .await;
        let forbidden = usecase
            .handle(
                &restricted(company, &["ticket:read"]),
                RepostTicketRequest {
                    id: ticket.id(),
                    harvest_id: None,
                },
            )
            .await;
        usecase
            .handle(
                &owner(company),
                RepostTicketRequest {
                    id: ticket.id(),
                    harvest_id: None,
                },
            )
            .await
            .unwrap();
        let again = usecase
            .handle(
                &owner(company),
                RepostTicketRequest {
                    id: ticket.id(),
                    harvest_id: None,
                },
            )
            .await;

        assert_eq!(not_found(&harvest), Some("harvest"));
        assert!(is_forbidden(&forbidden));
        assert_eq!(rule_code(&again), Some("ticket_not_repostable"));
        assert_eq!(fake.events().len(), 1);
    }
}
