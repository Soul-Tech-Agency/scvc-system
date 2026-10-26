use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::company_directory::{CompanyDirectory, DirectoryCompany};

#[derive(Default, Clone)]
pub struct FakeCompanyDirectory {
    companies: HashMap<Uuid, DirectoryCompany>,
}

impl FakeCompanyDirectory {
    pub fn with(mut self, company_id: Uuid, name: &str, document: &str) -> Self {
        self.companies.insert(
            company_id,
            DirectoryCompany {
                name: name.to_string(),
                document: document.to_string(),
            },
        );
        self
    }
}

#[async_trait]
impl CompanyDirectory for FakeCompanyDirectory {
    async fn find(&self, company_id: Uuid) -> Result<Option<DirectoryCompany>, UseCaseError> {
        Ok(self.companies.get(&company_id).cloned())
    }
}
