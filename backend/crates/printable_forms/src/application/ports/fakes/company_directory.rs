use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::CompanyKind;
use uuid::Uuid;

use crate::application::ports::company_directory::CompanyDirectory;

#[derive(Debug, Clone, Default)]
pub struct FakeCompanyDirectory {
    kinds: HashMap<Uuid, CompanyKind>,
}

impl FakeCompanyDirectory {
    pub fn with(mut self, company_id: Uuid, kind: CompanyKind) -> Self {
        self.kinds.insert(company_id, kind);
        self
    }
}

#[async_trait]
impl CompanyDirectory for FakeCompanyDirectory {
    async fn kind(&self, company_id: Uuid) -> Result<Option<CompanyKind>, UseCaseError> {
        Ok(self.kinds.get(&company_id).copied())
    }
}
