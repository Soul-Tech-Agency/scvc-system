use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::encontro_directory::EncontroDirectory;

#[derive(Default)]
pub struct FakeEncontroDirectory {
    live: Mutex<HashSet<(Uuid, Uuid)>>,
    failing: Mutex<bool>,
}

impl FakeEncontroDirectory {
    pub fn add(&self, company_id: Uuid, movement_id: Uuid) {
        self.live.lock().unwrap().insert((company_id, movement_id));
    }

    pub fn fail(&self) {
        *self.failing.lock().unwrap() = true;
    }
}

#[async_trait]
impl EncontroDirectory for FakeEncontroDirectory {
    async fn with_live_encontro(
        &self,
        company_id: Uuid,
        movement_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        if *self.failing.lock().unwrap() {
            return Err(UseCaseError::Gateway {
                service: "finance",
                source: Box::new(std::io::Error::other("finance is down")),
            });
        }
        let live = self.live.lock().unwrap();
        Ok(movement_ids
            .iter()
            .filter(|id| live.contains(&(company_id, **id)))
            .copied()
            .collect())
    }
}
