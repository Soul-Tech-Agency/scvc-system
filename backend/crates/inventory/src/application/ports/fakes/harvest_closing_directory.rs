use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::harvest_closing_directory::HarvestClosingDirectory;

#[derive(Default)]
pub struct FakeHarvestClosingDirectory {
    closed: HashSet<(Uuid, Uuid)>,
    asked: Mutex<Vec<Vec<Uuid>>>,
}

impl FakeHarvestClosingDirectory {
    pub fn closed(mut self, company_id: Uuid, harvest_id: Uuid) -> Self {
        self.closed.insert((company_id, harvest_id));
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

    async fn all_in_force(&self, company_id: Uuid) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(self
            .closed
            .iter()
            .filter(|(company, _)| *company == company_id)
            .map(|(_, harvest_id)| *harvest_id)
            .collect())
    }
}
