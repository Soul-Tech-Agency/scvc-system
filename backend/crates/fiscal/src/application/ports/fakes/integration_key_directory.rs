use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::integration_key_directory::IntegrationKeyDirectory;

#[derive(Default)]
pub struct FakeIntegrationKeyDirectory {
    revoked: Mutex<HashSet<Uuid>>,
    failing: bool,
}

impl FakeIntegrationKeyDirectory {
    pub fn revoke(&self, key_id: Uuid) {
        self.revoked.lock().unwrap().insert(key_id);
    }

    pub fn failing() -> Self {
        Self {
            failing: true,
            ..Self::default()
        }
    }
}

#[async_trait]
impl IntegrationKeyDirectory for FakeIntegrationKeyDirectory {
    async fn is_active(&self, _company_id: Uuid, key_id: Uuid) -> Result<bool, UseCaseError> {
        if self.failing {
            return Err(UseCaseError::NotFound("integration_key"));
        }
        Ok(!self.revoked.lock().unwrap().contains(&key_id))
    }
}
