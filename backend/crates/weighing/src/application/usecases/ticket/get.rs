use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TicketLabels, TicketSources};
use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::enterprise::entities::ticket::Ticket;

pub struct GetTicketRequest {
    pub id: Uuid,
}

pub struct GetTicketResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

pub struct GetTicketUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

impl GetTicketUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetTicketRequest,
    ) -> Result<GetTicketResponse, UseCaseError> {
        actor.require("ticket:read")?;

        let ticket = self
            .ticket_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        let labels = TicketLabels::load(&self.sources, actor.company_id(), &[&ticket]).await?;

        Ok(GetTicketResponse {
            data: ticket,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};
    use crate::application::usecases::ticket::update::{UpdateTicketRequest, UpdateTicketUseCase};
    use crate::enterprise::value_objects::stock_status::StockStatus;

    fn usecase(world: &World) -> GetTicketUseCase {
        GetTicketUseCase::new(world.store.clone(), world.sources())
    }

    #[tokio::test]
    async fn returns_the_ticket_with_its_corrections_and_the_names_of_who_corrected() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        let clerk = member(world.company_id, &["ticket:update"]);
        UpdateTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &clerk,
                UpdateTicketRequest {
                    tractor_plate: Some(None),
                    ..UpdateTicketRequest::new(ticket.id(), "Placa digitada errada")
                },
            )
            .await
            .unwrap();

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &["ticket:read"]),
                GetTicketRequest { id: ticket.id() },
            )
            .await
            .unwrap();

        assert!(response.data.is_corrected());
        assert_eq!(response.data.corrections()[0].fields(), ["tractor_plate"]);
        assert_eq!(response.labels.user_name(clerk.user_id().unwrap()), None);
        assert_eq!(
            response.labels.user_name(world.scale.responsible_user_id()),
            Some("Ana Souza")
        );
    }

    #[tokio::test]
    async fn a_removed_ticket_or_one_of_another_company_is_not_found() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;

        assert!(matches!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), GetTicketRequest { id: ticket.id() })
                .await,
            Err(UseCaseError::NotFound("ticket"))
        ));
        world
            .store
            .update_ticket(ticket.id(), |ticket| ticket.remove().unwrap());
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(world.company_id),
                    GetTicketRequest { id: ticket.id() }
                )
                .await,
            Err(UseCaseError::NotFound("ticket"))
        ));
    }

    #[tokio::test]
    async fn requires_ticket_read() {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["scale:read"]),
                    GetTicketRequest { id: ticket.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("ticket:read"))
        ));
    }
}
