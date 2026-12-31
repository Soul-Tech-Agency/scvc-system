use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::exit_ticket_directory::{ExitTicket, ExitTicketDirectory};

#[derive(Default)]
pub struct FakeExitTicketDirectory {
    tickets: HashMap<(Uuid, Uuid), ExitTicket>,
}

impl FakeExitTicketDirectory {
    /// A ticket in the stock, with no harvest of its own.
    pub fn posted(mut self, company_id: Uuid, ticket_id: Uuid, code: &str) -> Self {
        let ticket = ExitTicket {
            code: code.to_string(),
            harvest_chosen: false,
            redone_by_scale: false,
            stock_working: false,
        };
        self.tickets.insert((company_id, ticket_id), ticket);
        self
    }

    pub fn change(mut self, company_id: Uuid, id: Uuid, change: fn(&mut ExitTicket)) -> Self {
        change(self.tickets.get_mut(&(company_id, id)).unwrap());
        self
    }
}

#[async_trait]
impl ExitTicketDirectory for FakeExitTicketDirectory {
    async fn exit_tickets(
        &self,
        company_id: Uuid,
        ticket_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, ExitTicket>, UseCaseError> {
        Ok(ticket_ids
            .iter()
            .filter_map(|id| Some((*id, self.tickets.get(&(company_id, *id))?.clone())))
            .collect())
    }
}
