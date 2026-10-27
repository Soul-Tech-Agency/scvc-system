use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::planting_directory::{PlantingDirectory, PlantingInfo};

#[derive(Default)]
pub struct FakePlantingDirectory {
    plantings: Mutex<Vec<(Uuid, PlantingInfo)>>,
}

impl FakePlantingDirectory {
    pub fn set(&self, company_id: Uuid, planting: PlantingInfo) {
        let mut plantings = self.plantings.lock().unwrap();
        plantings.retain(|(_, stored)| stored.id != planting.id);
        plantings.push((company_id, planting));
    }
}

#[async_trait]
impl PlantingDirectory for FakePlantingDirectory {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<PlantingInfo>, UseCaseError> {
        Ok(self
            .plantings
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, planting)| *company == company_id && ids.contains(&planting.id))
            .map(|(_, planting)| planting.clone())
            .collect())
    }
}
