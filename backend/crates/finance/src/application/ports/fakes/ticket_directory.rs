use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use chrono::{DateTime, Utc};

use crate::application::ports::ticket_directory::{
    MAX_SERVICE_TICKET_PAGE, RefusedExit, ServiceTicketInfo, ServiceTicketSearch, TicketDirectory,
    TicketInfo, TicketStockStatus,
};
use crate::enterprise::value_objects::calendar::{end_of, start_of};
use crate::enterprise::value_objects::ticket_direction::TicketDirection;

#[derive(Default)]
pub struct FakeTicketDirectory {
    tickets: Mutex<Vec<(Uuid, TicketInfo)>>,
    refused: Mutex<Vec<(Uuid, Option<Uuid>, RefusedExit)>>,
    service: Mutex<Vec<(Uuid, ServiceTicketInfo)>>,
    service_calls: Mutex<Vec<usize>>,
    awaiting_approval: Mutex<Vec<(Uuid, Uuid)>>,
    awaiting_without_harvest: Mutex<Vec<(Uuid, Uuid, DateTime<Utc>)>>,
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

    pub fn set_service(&self, company_id: Uuid, ticket: ServiceTicketInfo) {
        let mut service = self.service.lock().unwrap();
        service.retain(|(_, stored)| stored.id != ticket.id);
        service.push((company_id, ticket));
    }

    pub fn forget_service(&self, ticket_id: Uuid) {
        self.service
            .lock()
            .unwrap()
            .retain(|(_, stored)| stored.id != ticket_id);
    }

    pub fn service_calls(&self) -> Vec<usize> {
        self.service_calls.lock().unwrap().clone()
    }

    /// A ticket typed by hand for the harvest waits for approval.
    pub fn await_approval(&self, company_id: Uuid, harvest_id: Uuid) {
        self.awaiting_approval
            .lock()
            .unwrap()
            .push((company_id, harvest_id));
    }

    /// A ticket of the product typed by hand without a harvest waits for approval.
    pub fn await_approval_without_harvest(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        weighed_at: DateTime<Utc>,
    ) {
        self.awaiting_without_harvest
            .lock()
            .unwrap()
            .push((company_id, product_id, weighed_at));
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

    async fn manual_tickets_awaiting_approval(
        &self,
        company_id: Uuid,
        product_ids: &[Uuid],
        harvest_id: Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<i64, UseCaseError> {
        let chosen = self
            .awaiting_approval
            .lock()
            .unwrap()
            .iter()
            .filter(|waiting| **waiting == (company_id, harvest_id))
            .count();
        let without_harvest = self
            .awaiting_without_harvest
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, product, weighed_at)| {
                *company == company_id
                    && product_ids.contains(product)
                    && (from..=to).contains(weighed_at)
            })
            .count();
        Ok((chosen + without_harvest) as i64)
    }

    async fn service_tickets(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<ServiceTicketInfo>, UseCaseError> {
        self.service_calls.lock().unwrap().push(ids.len());
        Ok(self
            .service
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, ticket)| *company == company_id && ids.contains(&ticket.id))
            .map(|(_, ticket)| ticket.clone())
            .collect())
    }

    async fn search_service_tickets(
        &self,
        company_id: Uuid,
        search: ServiceTicketSearch,
    ) -> Result<Vec<ServiceTicketInfo>, UseCaseError> {
        let (from, until) = (start_of(search.from), end_of(search.until));
        let mut found: Vec<ServiceTicketInfo> = self
            .service
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, ticket)| {
                *company == company_id
                    && ticket.direction == TicketDirection::Inbound
                    && !ticket.third_party
                    && ticket.stock_status == TicketStockStatus::Posted
                    && ticket.owner_id == Some(search.owner_id)
                    && ticket.product_id == Some(search.product_id)
                    && ticket.second_weighing_at >= from
                    && ticket.second_weighing_at <= until
                    && search.after.is_none_or(|after| {
                        (ticket.second_weighing_at, ticket.id)
                            > (after.second_weighing_at, after.id)
                    })
            })
            .map(|(_, ticket)| ticket.clone())
            .collect();
        found.sort_by_key(|ticket| (ticket.second_weighing_at, ticket.id));
        found.truncate(usize::from(search.limit.clamp(1, MAX_SERVICE_TICKET_PAGE)));
        Ok(found)
    }
}
