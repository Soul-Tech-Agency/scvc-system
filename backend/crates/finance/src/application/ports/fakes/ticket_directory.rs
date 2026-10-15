use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::ticket_directory::{TicketDirectory, TicketInfo};

#[derive(Default)]
pub struct FakeTicketDirectory {
    tickets: Mutex<Vec<(Uuid, TicketInfo)>>,
}

impl FakeTicketDirectory {
    pub fn with(self, company_id: Uuid, ticket: TicketInfo) -> Self {
        self.set(company_id, ticket);
        self
    }

    pub fn set(&self, company_id: Uuid, ticket: TicketInfo) {
        self.tickets.lock().unwrap().push((company_id, ticket));
    }
}

#[async_trait]
impl TicketDirectory for FakeTicketDirectory {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<TicketInfo>, UseCaseError> {
        Ok(self
            .tickets
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, ticket)| *company == company_id && ids.contains(&ticket.id))
            .map(|(_, ticket)| ticket.clone())
            .collect())
    }
}
