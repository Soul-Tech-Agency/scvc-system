use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::planting_directory::{MachineInfo, PlantingDirectory, PlantingInfo};

#[derive(Default)]
pub struct FakePlantingDirectory {
    plantings: Mutex<Vec<(Uuid, PlantingInfo)>>,
    machines: Mutex<Vec<(Uuid, MachineInfo)>>,
}

impl FakePlantingDirectory {
    pub fn set(&self, company_id: Uuid, planting: PlantingInfo) {
        let mut plantings = self.plantings.lock().unwrap();
        plantings.retain(|(_, stored)| stored.id != planting.id);
        plantings.push((company_id, planting));
    }

    pub fn set_machine(&self, company_id: Uuid, machine: MachineInfo) {
        let mut machines = self.machines.lock().unwrap();
        machines.retain(|(_, stored)| stored.id != machine.id);
        machines.push((company_id, machine));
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

    async fn machines(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<MachineInfo>, UseCaseError> {
        Ok(self
            .machines
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, machine)| *company == company_id && ids.contains(&machine.id))
            .map(|(_, machine)| machine.clone())
            .collect())
    }
}
