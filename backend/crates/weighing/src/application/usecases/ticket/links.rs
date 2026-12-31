use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::linked_undo::LinkedUndo;
use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::enterprise::value_objects::ticket_link::TicketLink;

pub struct ListTicketLinksRequest {
    pub id: Uuid,
}

pub struct ListTicketLinksResponse {
    pub data: Vec<TicketLink>,
    /// Why this actor may not undo the posting; `None` too with nothing posted to undo.
    pub undo_refused: Option<&'static str>,
}

pub struct ListTicketLinksUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    linked_undo: LinkedUndo,
}

impl ListTicketLinksUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, linked_undo: LinkedUndo) -> Self {
        Self {
            ticket_repository,
            linked_undo,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListTicketLinksRequest,
    ) -> Result<ListTicketLinksResponse, UseCaseError> {
        actor.require("ticket:read")?;
        let company_id = actor.company_id();

        let ticket = self
            .ticket_repository
            .find_by_id(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        let links = &self.linked_undo.links;
        let mut data = links.links(company_id, ticket.id()).await?;
        let undo_refused = match ticket.stock().status() {
            StockStatus::Posted => self.linked_undo.refusal(actor, &data),
            _ => None,
        };
        if let Some(mut note) = links.received_note(company_id, ticket.id()).await? {
            if !actor.has("invoice:read") {
                note.reference = None;
            }
            data.push(note);
        }
        Ok(ListTicketLinksResponse { data, undo_refused })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::ticket_link_directory::FakeTicketLinkDirectory;
    use crate::application::usecases::fixtures::{World, linked_to, member, nota, owner};
    use crate::enterprise::value_objects::ticket_link::TicketLinkKind;

    #[tokio::test]
    async fn lists_what_is_linked_only_to_who_reads_tickets_of_the_company() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        let links = Arc::new(FakeTicketLinkDirectory::default());
        links.link(
            world.company_id,
            ticket.id(),
            TicketLink {
                kind: TicketLinkKind::Freight,
                reference: Some("12".to_string()),
                record_id: Some(Uuid::now_v7()),
                detail: None,
                allocated: false,
            },
        );
        let usecase = ListTicketLinksUseCase::new(
            world.store.clone(),
            LinkedUndo::switched_on(links.clone()),
        );
        let request = || ListTicketLinksRequest { id: ticket.id() };

        assert!(matches!(
            usecase
                .handle(&member(world.company_id, &["ticket:update"]), request())
                .await,
            Err(UseCaseError::Forbidden("ticket:read"))
        ));
        assert!(matches!(
            usecase.handle(&owner(Uuid::now_v7()), request()).await,
            Err(UseCaseError::NotFound("ticket"))
        ));
        assert_eq!(links.calls(), 0);

        let listed = usecase
            .handle(&member(world.company_id, &["ticket:read"]), request())
            .await
            .unwrap()
            .data;
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].kind, TicketLinkKind::Freight);
    }

    #[tokio::test]
    async fn who_may_not_undo_the_posting_is_told_only_while_there_is_one() {
        for status in [StockStatus::Posted, StockStatus::Reverted] {
            let world = World::new().linked();
            let ticket = world.ticket_in(status).await;
            let usecase =
                ListTicketLinksUseCase::new(world.store.clone(), linked_to(&ticket, nota("1234")));
            let undo_refused = async |granted: &[&str]| {
                usecase
                    .handle(
                        &member(world.company_id, granted),
                        ListTicketLinksRequest { id: ticket.id() },
                    )
                    .await
                    .unwrap()
                    .undo_refused
            };

            assert_eq!(
                undo_refused(&["ticket:read"]).await.is_some(),
                status == StockStatus::Posted
            );
            assert_eq!(
                undo_refused(&["ticket:read", "linked_ticket:manage"]).await,
                None
            );
        }
    }

    #[tokio::test]
    async fn the_tied_note_is_told_and_its_number_only_to_who_reads_invoices() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        let links = Arc::new(FakeTicketLinkDirectory::default());
        let note = TicketLink {
            kind: TicketLinkKind::Nfe,
            reference: Some("4820".to_string()),
            record_id: Some(Uuid::now_v7()),
            detail: None,
            allocated: false,
        };
        links.tie(world.company_id, ticket.id(), note.clone());
        let usecase =
            ListTicketLinksUseCase::new(world.store.clone(), LinkedUndo::switched_on(links));
        let without_number = TicketLink {
            reference: None,
            ..note.clone()
        };

        for (permissions, expected) in [
            (&["ticket:read", "invoice:read"][..], note),
            (&["ticket:read"], without_number),
        ] {
            let listed = usecase
                .handle(
                    &member(world.company_id, permissions),
                    ListTicketLinksRequest { id: ticket.id() },
                )
                .await
                .unwrap();

            assert_eq!(listed.data, [expected], "{permissions:?}");
            assert_eq!(listed.undo_refused, None);
        }
    }
}
