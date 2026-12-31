use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::company_directory::CompanyDirectory;

/// Every company exists but the removed ones.
#[derive(Default)]
pub struct FakeCompanyDirectory {
    removed: Mutex<HashSet<Uuid>>,
}

impl FakeCompanyDirectory {
    pub fn remove(&self, company_id: Uuid) {
        self.removed.lock().unwrap().insert(company_id);
    }

    pub fn bring_back(&self, company_id: Uuid) {
        self.removed.lock().unwrap().remove(&company_id);
    }
}

#[async_trait]
impl CompanyDirectory for FakeCompanyDirectory {
    async fn name(&self, company_id: Uuid) -> Result<Option<String>, UseCaseError> {
        let removed = self.removed.lock().unwrap().contains(&company_id);
        Ok((!removed).then(|| "Fazenda Exemplo".to_string()))
    }
}
