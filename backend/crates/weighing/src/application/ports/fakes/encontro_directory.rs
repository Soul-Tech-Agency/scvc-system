use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::encontro_directory::EncontroDirectory;

#[derive(Default)]
pub struct FakeEncontroDirectory {
    live: Mutex<HashSet<(Uuid, Uuid)>>,
}

impl FakeEncontroDirectory {
    pub fn add(&self, company_id: Uuid, movement_id: Uuid) {
        self.live.lock().unwrap().insert((company_id, movement_id));
    }
}

#[async_trait]
impl EncontroDirectory for FakeEncontroDirectory {
    async fn with_live_encontro(
        &self,
        company_id: Uuid,
        movement_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let live = self.live.lock().unwrap();
        Ok(movement_ids
            .iter()
            .filter(|id| live.contains(&(company_id, **id)))
            .copied()
            .collect())
    }
}
