use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::company_directory::CompanyDirectory;

#[derive(Default)]
pub struct FakeCompanyDirectory {
    names: Mutex<HashMap<Uuid, String>>,
}

impl FakeCompanyDirectory {
    pub fn named(&self, company_id: Uuid, name: &str) {
        self.names
            .lock()
            .unwrap()
            .insert(company_id, name.to_string());
    }
}

#[async_trait]
impl CompanyDirectory for FakeCompanyDirectory {
    async fn name(&self, company_id: Uuid) -> Result<Option<String>, UseCaseError> {
        Ok(self.names.lock().unwrap().get(&company_id).cloned())
    }
}
