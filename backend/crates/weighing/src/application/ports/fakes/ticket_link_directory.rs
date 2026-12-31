use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::ticket_link_directory::TicketLinkDirectory;
use crate::enterprise::value_objects::ticket_link::TicketLink;

#[derive(Default)]
pub struct FakeTicketLinkDirectory {
    links: Mutex<HashMap<(Uuid, Uuid), Vec<TicketLink>>>,
    notes: Mutex<HashMap<(Uuid, Uuid), TicketLink>>,
    failing: Mutex<HashSet<Uuid>>,
    unanswered: Mutex<HashSet<Uuid>>,
    calls: Mutex<usize>,
}

impl FakeTicketLinkDirectory {
    pub fn link(&self, company_id: Uuid, ticket_id: Uuid, link: TicketLink) {
        self.links
            .lock()
            .unwrap()
            .entry((company_id, ticket_id))
            .or_default()
            .push(link);
    }

    pub fn tie(&self, company_id: Uuid, ticket_id: Uuid, note: TicketLink) {
        self.notes
            .lock()
            .unwrap()
            .insert((company_id, ticket_id), note);
    }

    pub fn fail_for(&self, ticket_id: Uuid) {
        self.failing.lock().unwrap().insert(ticket_id);
    }

    /// The reading of this ticket's links never ends.
    pub fn hang_for(&self, ticket_id: Uuid) {
        self.unanswered.lock().unwrap().insert(ticket_id);
    }

    pub fn calls(&self) -> usize {
        *self.calls.lock().unwrap()
    }
}

#[async_trait]
impl TicketLinkDirectory for FakeTicketLinkDirectory {
    async fn links(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
    ) -> Result<Vec<TicketLink>, UseCaseError> {
        *self.calls.lock().unwrap() += 1;
        let unanswered = self.unanswered.lock().unwrap().contains(&ticket_id);
        if unanswered {
            std::future::pending::<()>().await;
        }
        if self.failing.lock().unwrap().contains(&ticket_id) {
            return Err(UseCaseError::Gateway {
                service: "ticket_links",
                source: "unavailable".into(),
            });
        }
        Ok(self
            .links
            .lock()
            .unwrap()
            .get(&(company_id, ticket_id))
            .cloned()
            .unwrap_or_default())
    }

    async fn received_note(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
    ) -> Result<Option<TicketLink>, UseCaseError> {
        Ok(self
            .notes
            .lock()
            .unwrap()
            .get(&(company_id, ticket_id))
            .cloned())
    }
}
