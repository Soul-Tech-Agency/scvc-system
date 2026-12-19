use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::harvest_closing_directory::{
    ClosingCoverLine, CoverSurplusTicket, HarvestClosingDirectory,
};

#[derive(Default)]
pub struct FakeHarvestClosingDirectory {
    closed: HashSet<(Uuid, Uuid)>,
    asked: Mutex<Vec<Vec<Uuid>>>,
    surplus_tickets: HashMap<(Uuid, Uuid), CoverSurplusTicket>,
    closings: HashSet<(Uuid, Uuid)>,
    cover_lines: HashMap<(Uuid, Uuid, Uuid), (Uuid, i64)>,
}

impl FakeHarvestClosingDirectory {
    pub fn closed(mut self, company_id: Uuid, harvest_id: Uuid) -> Self {
        self.closed.insert((company_id, harvest_id));
        self
    }

    /// A refused load of a "Cobrir com entrada" closing.
    pub fn with_surplus_ticket(
        mut self,
        company_id: Uuid,
        ticket_id: Uuid,
        ticket: CoverSurplusTicket,
    ) -> Self {
        self.surplus_tickets.insert((company_id, ticket_id), ticket);
        self.closings.insert((company_id, ticket.closing_id));
        self
    }

    /// A closing with no "Cobrir com entrada" line.
    pub fn with_closing(mut self, company_id: Uuid, closing_id: Uuid) -> Self {
        self.closings.insert((company_id, closing_id));
        self
    }

    /// A closing's "Cobrir com entrada" line for a product.
    pub fn with_cover_line(
        mut self,
        company_id: Uuid,
        closing_id: Uuid,
        product_id: Uuid,
        harvest_id: Uuid,
        negative_quantity: i64,
    ) -> Self {
        self.closings.insert((company_id, closing_id));
        self.cover_lines.insert(
            (company_id, closing_id, product_id),
            (harvest_id, negative_quantity),
        );
        self
    }

    /// Every list of harvests asked about, in order.
    pub fn asked(&self) -> Vec<Vec<Uuid>> {
        self.asked.lock().unwrap().clone()
    }
}

#[async_trait]
impl HarvestClosingDirectory for FakeHarvestClosingDirectory {
    async fn in_force(
        &self,
        company_id: Uuid,
        harvest_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        self.asked.lock().unwrap().push(harvest_ids.to_vec());
        Ok(harvest_ids
            .iter()
            .copied()
            .filter(|harvest_id| self.closed.contains(&(company_id, *harvest_id)))
            .collect())
    }

    async fn cover_surplus_ticket(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
    ) -> Result<Option<CoverSurplusTicket>, UseCaseError> {
        Ok(self.surplus_tickets.get(&(company_id, ticket_id)).copied())
    }

    async fn cover_line(
        &self,
        company_id: Uuid,
        closing_id: Uuid,
        product_id: Uuid,
    ) -> Result<ClosingCoverLine, UseCaseError> {
        if !self.closings.contains(&(company_id, closing_id)) {
            return Ok(ClosingCoverLine::ClosingNotFound);
        }
        Ok(
            match self.cover_lines.get(&(company_id, closing_id, product_id)) {
                Some(&(harvest_id, negative_quantity)) => ClosingCoverLine::Cover {
                    harvest_id,
                    negative_quantity,
                },
                None => ClosingCoverLine::NotCover,
            },
        )
    }
}
