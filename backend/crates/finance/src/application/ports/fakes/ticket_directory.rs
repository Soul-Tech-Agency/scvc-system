use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use chrono::{DateTime, Utc};

use crate::application::ports::ticket_directory::{RefusedExit, TicketDirectory, TicketInfo};

#[derive(Default)]
pub struct FakeTicketDirectory {
    tickets: Mutex<Vec<(Uuid, TicketInfo)>>,
    refused: Mutex<Vec<(Uuid, Option<Uuid>, RefusedExit)>>,
}

impl FakeTicketDirectory {
    pub fn with(self, company_id: Uuid, ticket: TicketInfo) -> Self {
        self.set(company_id, ticket);
        self
    }

    pub fn set(&self, company_id: Uuid, ticket: TicketInfo) {
        self.tickets.lock().unwrap().push((company_id, ticket));
    }

    pub fn refuse(&self, company_id: Uuid, harvest_id: Option<Uuid>, exit: RefusedExit) {
        self.refused
            .lock()
            .unwrap()
            .push((company_id, harvest_id, exit));
    }

    pub fn clear_refused(&self) {
        self.refused.lock().unwrap().clear();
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

    async fn refused_own_stock_exits(
        &self,
        company_id: Uuid,
        product_ids: &[Uuid],
        harvest_id: Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<RefusedExit>, UseCaseError> {
        let mut found: Vec<RefusedExit> = self
            .refused
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, harvest, exit)| {
                *company == company_id
                    && harvest.is_none_or(|harvest| harvest == harvest_id)
                    && product_ids.contains(&exit.product_id)
                    && exit.second_weighing_at >= from
                    && exit.second_weighing_at <= to
            })
            .map(|(_, _, exit)| exit.clone())
            .collect();
        found.sort_by_key(|exit| (exit.second_weighing_at, exit.id));
        Ok(found)
    }
}
