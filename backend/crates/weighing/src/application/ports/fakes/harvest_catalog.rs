use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::harvest_catalog::HarvestCatalog;

#[derive(Default)]
pub struct FakeHarvestCatalog {
    harvests: HashMap<(Uuid, Uuid), String>,
}

impl FakeHarvestCatalog {
    pub fn with(mut self, company_id: Uuid, harvest_id: Uuid, name: &str) -> Self {
        self.harvests
            .insert((company_id, harvest_id), name.to_string());
        self
    }
}

#[async_trait]
impl HarvestCatalog for FakeHarvestCatalog {
    async fn exists(&self, company_id: Uuid, harvest_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(self.harvests.contains_key(&(company_id, harvest_id)))
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(ids
            .iter()
            .filter_map(|id| {
                self.harvests
                    .get(&(company_id, *id))
                    .map(|name| (*id, name.clone()))
            })
            .collect())
    }
}
