use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::owner_count::OwnerCount;

#[derive(Default)]
pub struct FakeOwnerCount {
    counts: Mutex<HashMap<Uuid, u32>>,
}

impl FakeOwnerCount {
    pub fn set(&self, company_id: Uuid, count: u32) {
        self.counts.lock().unwrap().insert(company_id, count);
    }
}

#[async_trait]
impl OwnerCount for FakeOwnerCount {
    async fn owner_count(&self, company_id: Uuid) -> Result<u32, UseCaseError> {
        Ok(self
            .counts
            .lock()
            .unwrap()
            .get(&company_id)
            .copied()
            .unwrap_or(1))
    }
}
