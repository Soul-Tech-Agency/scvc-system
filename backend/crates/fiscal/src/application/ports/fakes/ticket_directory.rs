use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::ticket_directory::{TicketDirectory, TicketInfo};

#[derive(Default)]
pub struct FakeTicketDirectory {
    tickets: Vec<(Uuid, TicketInfo)>,
}

impl FakeTicketDirectory {
    pub fn with(mut self, company_id: Uuid, id: Uuid, plates: &[&str]) -> Self {
        self.tickets.push((
            company_id,
            TicketInfo {
                id,
                plates: plates.iter().map(|plate| plate.to_string()).collect(),
            },
        ));
        self
    }
}

#[async_trait]
impl TicketDirectory for FakeTicketDirectory {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<TicketInfo>, UseCaseError> {
        Ok(self
            .tickets
            .iter()
            .filter(|(company, ticket)| *company == company_id && ids.contains(&ticket.id))
            .map(|(_, ticket)| ticket.clone())
            .collect())
    }
}
