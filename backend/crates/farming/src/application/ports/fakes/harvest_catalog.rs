use std::sync::Mutex;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::harvest_catalog::{CatalogHarvest, HarvestCatalog};

#[derive(Default)]
pub struct FakeHarvestCatalog {
    harvests: Mutex<Vec<(Uuid, CatalogHarvest)>>,
}

impl FakeHarvestCatalog {
    pub fn add(
        &self,
        company_id: Uuid,
        name: &str,
        crop: &str,
        season: Option<&str>,
        period: (&str, &str),
    ) -> CatalogHarvest {
        let harvest = CatalogHarvest {
            id: Uuid::now_v7(),
            name: name.to_string(),
            crop: crop.to_string(),
            season: season.map(str::to_string),
            starts_on: period.0.parse::<NaiveDate>().unwrap(),
            ends_on: period.1.parse::<NaiveDate>().unwrap(),
        };
        self.harvests
            .lock()
            .unwrap()
            .push((company_id, harvest.clone()));
        harvest
    }

    pub fn forget(&self, id: Uuid) {
        self.harvests
            .lock()
            .unwrap()
            .retain(|(_, harvest)| harvest.id != id);
    }
}

#[async_trait]
impl HarvestCatalog for FakeHarvestCatalog {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<CatalogHarvest>, UseCaseError> {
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
