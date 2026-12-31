use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TicketAliasMap, TicketLabels, TicketSources, personal_fields, ticket_json};
use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::enterprise::entities::ticket::Ticket;

pub struct PurgeTicketRequest {
    pub id: Uuid,
}

pub struct PurgeTicketResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

pub struct PurgeTicketUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

impl PurgeTicketUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeTicketRequest,
    ) -> Result<PurgeTicketResponse, UseCaseError> {
        actor.require_owner()?;

        let ticket = self
            .ticket_repository
            .find_any(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        ticket.ensure_purgeable()?;
        if !self
            .ticket_repository
            .find_redos(actor.company_id(), ticket.id())
            .await?
            .is_empty()
        {
            return Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
                code: "ticket_has_scale_history",
                message: "Este ticket tem histórico da balança e não pode ser apagado de vez."
                    .to_string(),
            }));
        }
        let labels = TicketLabels::load(&self.sources, actor.company_id(), &[&ticket]).await?;
        let aliases =
            TicketAliasMap::load(&self.sources.aliases, actor.company_id(), &[&ticket]).await?;
        let action = ActionPerformed::new(actor, "weighing.ticket.purge", "ticket", ticket.id())
            .before(ticket_json(&ticket))
            .personal_fields(personal_fields(&[&ticket]))
            .subject_ids(aliases.partner_ids(&ticket));
        self.ticket_repository.purge(&ticket, &action).await?;

        Ok(PurgeTicketResponse {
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
    use crate::application::usecases::ticket::register::RegisterTicketUseCase;
    use crate::enterprise::value_objects::stock_status::StockStatus;

    fn usecase(world: &World) -> PurgeTicketUseCase {
        PurgeTicketUseCase::new(world.store.clone(), world.sources())
    }

    #[tokio::test]
    async fn purging_a_removed_ticket_frees_its_id_in_the_scale() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        world
            .store
            .update_ticket(ticket.id(), |ticket| ticket.remove().unwrap());

        let purged = usecase(&world)
            .handle(
                &owner(world.company_id),
                PurgeTicketRequest { id: ticket.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(purged.id(), ticket.id());
        assert!(world.store.ticket(ticket.id()).is_none());
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "weighing.ticket.purge");
        assert!(action.after.is_none());
        let again = RegisterTicketUseCase::new(world.store.clone(), world.sources())
            .handle(&owner(world.company_id), world.request())
            .await
            .unwrap();
        assert!(again.created);
    }

    #[tokio::test]
    async fn a_ticket_in_the_stock_is_not_purged() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;

        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(world.company_id),
                    PurgeTicketRequest { id: ticket.id() }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "ticket_in_stock",
                ..
            }))
        ));
        assert!(world.store.ticket(ticket.id()).is_some());
    }

    #[tokio::test]
    async fn only_an_owner_of_the_company_purges() {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["ticket:delete"]),
                    PurgeTicketRequest { id: ticket.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    PurgeTicketRequest { id: ticket.id() }
                )
                .await,
            Err(UseCaseError::NotFound("ticket"))
        ));
    }

    #[tokio::test]
    async fn the_refusal_asks_for_the_reversal_in_every_status_in_the_stock() {
        for status in [
            StockStatus::Requested,
            StockStatus::Posted,
            StockStatus::ReversalRequested,
        ] {
            let world = World::new().linked();
            let ticket = world.ticket_in(status).await;

            match usecase(&world)
                .handle(
                    &owner(world.company_id),
                    PurgeTicketRequest { id: ticket.id() },
                )
                .await
            {
                Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                    assert_eq!(code, "ticket_in_stock", "{status:?}");
                    assert_eq!(
                        message,
                        "Desfaça o lançamento do ticket no estoque antes de removê-lo."
                    );
                }
                other => panic!(
                    "{status:?}: expected ticket_in_stock, got {:?}",
                    other.err()
                ),
            }
            assert!(world.store.ticket(ticket.id()).is_some(), "{status:?}");
            assert!(world.store.actions().is_empty(), "{status:?}");
        }
    }

    #[tokio::test]
    async fn an_integration_key_never_purges_and_a_ticket_not_removed_can_be_purged() {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;
        let everything: Vec<&str> = crate::PERMISSIONS.to_vec();

        let by_key = usecase(&world)
            .handle(
                &crate::application::usecases::fixtures::integration(world.company_id, &everything),
                PurgeTicketRequest { id: ticket.id() },
            )
            .await;
        let by_owner = usecase(&world)
            .handle(
                &owner(world.company_id),
                PurgeTicketRequest { id: ticket.id() },
            )
            .await;

        assert!(matches!(by_key, Err(UseCaseError::Forbidden("owner"))));
        assert!(by_owner.is_ok());
        assert!(world.store.ticket(ticket.id()).is_none());
    }

    #[tokio::test]
    async fn a_ticket_with_scale_history_is_never_purged() {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;
        world.detect_removal(ticket.id());
        world
            .store
            .update_ticket(ticket.id(), |ticket| ticket.remove().unwrap());

        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(world.company_id),
                    PurgeTicketRequest { id: ticket.id() }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "ticket_has_scale_history",
                ..
            }))
        ));
        assert!(world.store.ticket(ticket.id()).is_some());
        assert!(world.store.actions().is_empty());
    }
}
