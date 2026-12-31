use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::harvest_closing_directory::HarvestClosingDirectory;

#[derive(Default)]
pub struct FakeHarvestClosingDirectory {
    closed: HashSet<(Uuid, Uuid)>,
    kept: HashMap<(Uuid, Uuid, Uuid), i64>,
    asked: Mutex<Vec<Vec<Uuid>>>,
}

impl FakeHarvestClosingDirectory {
    pub fn closed(mut self, company_id: Uuid, harvest_id: Uuid) -> Self {
        self.closed.insert((company_id, harvest_id));
        self
    }

    /// Closed, keeping these grams of the company's own product.
    pub fn keeping(
        mut self,
        company_id: Uuid,
        harvest_id: Uuid,
        product_id: Uuid,
        stock: i64,
    ) -> Self {
        self.kept
            .insert((company_id, harvest_id, product_id), stock);
        self.closed(company_id, harvest_id)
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

    async fn all_in_force(&self, company_id: Uuid) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(self
            .closed
            .iter()
            .filter(|(company, _)| *company == company_id)
            .map(|(_, harvest_id)| *harvest_id)
            .collect())
    }

    async fn stock_kept(
        &self,
        company_id: Uuid,
        harvest_ids: &[Uuid],
    ) -> Result<HashMap<(Uuid, Uuid), i64>, UseCaseError> {
        Ok(self
            .kept
            .iter()
            .filter(|((company, harvest_id, _), _)| {
                *company == company_id && harvest_ids.contains(harvest_id)
            })
            .map(|((_, harvest_id, product_id), stock)| ((*harvest_id, *product_id), *stock))
            .collect())
    }
}
