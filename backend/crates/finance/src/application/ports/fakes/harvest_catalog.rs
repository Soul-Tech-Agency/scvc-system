use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::harvest_catalog::{HarvestCatalog, HarvestInfo};

#[derive(Default)]
pub struct FakeHarvestCatalog {
    harvests: Mutex<Vec<(Uuid, HarvestInfo)>>,
}

impl FakeHarvestCatalog {
    pub fn with(self, company_id: Uuid, harvest: HarvestInfo) -> Self {
        self.set(company_id, harvest);
        self
    }

    pub fn set(&self, company_id: Uuid, harvest: HarvestInfo) {
        self.harvests.lock().unwrap().push((company_id, harvest));
    }
}

#[async_trait]
impl HarvestCatalog for FakeHarvestCatalog {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<HarvestInfo>, UseCaseError> {
        Ok(self
            .harvests
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, harvest)| *company == company_id && ids.contains(&harvest.id))
            .map(|(_, harvest)| harvest.clone())
            .collect())
    }
}
