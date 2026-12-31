use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::harvest_catalog::HarvestCatalog;

#[derive(Default)]
pub struct FakeHarvestCatalog {
    harvests: HashMap<(Uuid, Uuid), String>,
    by_date: Mutex<Option<Option<Uuid>>>,
}

impl FakeHarvestCatalog {
    pub fn with(mut self, company_id: Uuid, harvest_id: Uuid, name: &str) -> Self {
        self.harvests
            .insert((company_id, harvest_id), name.to_string());
        self
    }

    pub fn answer_dates_with(&self, harvest: Option<Option<Uuid>>) {
        *self.by_date.lock().unwrap() = harvest;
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

    async fn harvest_at(
        &self,
        _company_id: Uuid,
        _product_id: Uuid,
        _at: DateTime<Utc>,
    ) -> Result<Option<Option<Uuid>>, UseCaseError> {
        Ok(*self.by_date.lock().unwrap())
    }
}
