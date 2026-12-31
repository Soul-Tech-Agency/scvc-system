use std::sync::Arc;

use shared_kernel::{Actor, Detailed, DetailedStatus, UseCaseError, root_cause};
use uuid::Uuid;

use crate::application::ports::ticket_link_directory::TicketLinkDirectory;
use crate::enterprise::value_objects::ticket_link::TicketLink;

/// Off until a release after the one that lets an owner give `linked_ticket:manage` (#173): on,
/// `ticket:update` alone no longer undoes a ticket tied to a nota, a contract or a bill.
pub const LINKED_UNDO_PERMISSION_ACTIVE: bool = false;

const PERMISSION: &str = "linked_ticket:manage";
const WHO_MAY: &str = "Este ticket está ligado a nota, contrato ou conta. Só o dono, ou quem tem a permissão “Desfazer ticket ligado a nota, contrato ou conta”, pode desfazer.";
const BY_THE_SCREEN: &str = "Este ticket está ligado a nota, contrato ou conta. Desfaça pela tela do ticket, onde aparece tudo o que está ligado.";
const UNREAD: &str = "Não foi possível ver o que está ligado a este ticket. Tente de novo.";

/// Who may undo a posted ticket tied to a nota, a contract or a bill.
#[derive(Clone)]
pub struct LinkedUndo {
    pub(super) links: Arc<dyn TicketLinkDirectory>,
    active: bool,
}

impl LinkedUndo {
    pub fn new(links: Arc<dyn TicketLinkDirectory>) -> Self {
        Self {
            links,
            active: LINKED_UNDO_PERMISSION_ACTIVE,
        }
    }

    #[cfg(test)]
    pub fn switched_on(links: Arc<dyn TicketLinkDirectory>) -> Self {
        Self {
            links,
            active: true,
        }
    }

    /// Why this actor may not undo a posted ticket with these links.
    pub fn refusal(&self, actor: &Actor, links: &[TicketLink]) -> Option<&'static str> {
        if !self.active || !links.iter().any(TicketLink::restricts_undo) {
            return None;
        }
        if actor.caller().assistant_connection_id().is_some() {
            return Some(BY_THE_SCREEN);
        }
        (!actor.has(PERMISSION)).then_some(WHO_MAY)
    }

    /// Reads what is linked to the ticket now and refuses who may not undo it; links that can't be
    /// read stop the undo. While the rule is off nothing is read and nobody is refused.
    pub async fn check(
        &self,
        actor: &Actor,
        ticket_id: Uuid,
    ) -> Result<Vec<TicketLink>, UseCaseError> {
        if !self.active {
            return Ok(Vec::new());
        }
        let links = self
            .links
            .links(actor.company_id(), ticket_id)
            .await
            .map_err(|error| {
                tracing::error!(
                    error = %root_cause(&error),
                    %ticket_id,
                    "the links of a ticket to undo were not read"
                );
                UseCaseError::from(Detailed::new(
                    DetailedStatus::ServiceUnavailable,
                    "links_unavailable",
                    UNREAD,
                ))
            })?;
        match self.refusal(actor, &links) {
            Some(message) => Err(UseCaseError::ForbiddenBecause {
                permission: PERMISSION,
                message: message.to_string(),
            }),
            None => Ok(links),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::ticket_link_directory::FakeTicketLinkDirectory;
    use crate::application::usecases::fixtures::{integration, member, nota, owner};
    use crate::enterprise::value_objects::ticket_link::{TicketLinkDetail, TicketLinkKind};

    const BOTH: [&str; 2] = ["ticket:update", PERMISSION];

    #[tokio::test]
    async fn only_an_owner_or_who_has_the_permission_undoes_a_linked_ticket() {
        let (company_id, ticket_id) = (Uuid::now_v7(), Uuid::now_v7());
        let links = Arc::new(FakeTicketLinkDirectory::default());
        links.link(company_id, ticket_id, nota("1234"));
        let undo = LinkedUndo::switched_on(links);
        let connection = Uuid::now_v7();

        for (actor, refused) in [
            (owner(company_id), None),
            (member(company_id, &BOTH), None),
            (member(company_id, &["ticket:update"]), Some(WHO_MAY)),
            (integration(company_id, &["ticket:update"]), Some(WHO_MAY)),
            (
                owner(company_id).with_assistant_connection(connection),
                Some(BY_THE_SCREEN),
            ),
            (
                member(company_id, &BOTH).with_assistant_connection(connection),
                Some(BY_THE_SCREEN),
            ),
        ] {
            assert_eq!(undo.refusal(&actor, &[nota("1234")]), refused);
            match (undo.check(&actor, ticket_id).await, refused) {
                (Ok(read), None) => assert_eq!(read, [nota("1234")]),
                (Err(UseCaseError::ForbiddenBecause { message, .. }), Some(text)) => {
                    assert_eq!(message, text)
                }
                (other, _) => panic!("{other:?}"),
            }
            assert_eq!(undo.refusal(&actor, &[]), None);
            assert_eq!(undo.check(&actor, Uuid::now_v7()).await.unwrap(), []);
        }
    }

    #[tokio::test]
    async fn a_sale_holds_nothing_until_it_has_a_bill_and_each_undo_reads_again() {
        let (company_id, ticket_id) = (Uuid::now_v7(), Uuid::now_v7());
        let links = Arc::new(FakeTicketLinkDirectory::default());
        let sale = |title_id| TicketLink {
            kind: TicketLinkKind::Sale,
            detail: Some(TicketLinkDetail {
                title_id,
                ..TicketLinkDetail::default()
            }),
            ..nota("31")
        };
        links.link(company_id, ticket_id, sale(None));
        let undo = LinkedUndo::switched_on(links.clone());
        let person = member(company_id, &["ticket:update"]);

        assert!(undo.check(&person, ticket_id).await.is_ok());
        links.link(company_id, ticket_id, sale(Some(Uuid::now_v7())));

        assert!(matches!(
            undo.check(&person, ticket_id).await,
            Err(UseCaseError::ForbiddenBecause {
                permission: PERMISSION,
                ..
            })
        ));
    }

    #[tokio::test]
    async fn links_that_cannot_be_read_stop_even_an_owner() {
        let (company_id, ticket_id) = (Uuid::now_v7(), Uuid::now_v7());
        let links = Arc::new(FakeTicketLinkDirectory::default());
        links.fail_for(ticket_id);

        let error = LinkedUndo::switched_on(links)
            .check(&owner(company_id), ticket_id)
            .await
            .unwrap_err();

        let UseCaseError::Detailed(detailed) = error else {
            panic!("{error:?}");
        };
        assert_eq!(detailed.status, DetailedStatus::ServiceUnavailable);
        assert_eq!(detailed.code, "links_unavailable");
        assert_eq!(detailed.message, UNREAD);
    }

    #[tokio::test]
    async fn while_it_is_off_nothing_is_read_and_nobody_is_refused() {
        let (company_id, ticket_id) = (Uuid::now_v7(), Uuid::now_v7());
        let links = Arc::new(FakeTicketLinkDirectory::default());
        links.link(company_id, ticket_id, nota("1234"));
        links.fail_for(ticket_id);
        let undo = LinkedUndo {
            links: links.clone(),
            active: false,
        };
        let person = member(company_id, &["ticket:update"]);

        assert_eq!(undo.check(&person, ticket_id).await.unwrap(), []);
        assert_eq!(undo.refusal(&person, &[nota("1234")]), None);
        assert_eq!(links.calls(), 0);
    }
}
