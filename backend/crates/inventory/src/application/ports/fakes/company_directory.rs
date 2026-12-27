use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::Document;
use uuid::Uuid;

use crate::application::ports::company_directory::CompanyDirectory;

#[derive(Default)]
pub struct FakeCompanyDirectory {
    documents: HashMap<Uuid, Document>,
    names: HashMap<Uuid, String>,
}

impl FakeCompanyDirectory {
    pub fn with(mut self, company_id: Uuid, document: &str) -> Self {
        self.documents
            .insert(company_id, Document::new(document).unwrap());
        self
    }

    pub fn named(mut self, company_id: Uuid, name: &str) -> Self {
        self.names.insert(company_id, name.to_string());
        self
    }
}

#[async_trait]
impl CompanyDirectory for FakeCompanyDirectory {
    async fn documents(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, Document>, UseCaseError> {
        Ok(ids
            .iter()
            .filter_map(|id| {
                self.documents
                    .get(id)
                    .map(|document| (*id, document.clone()))
            })
            .collect())
    }

    async fn names(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(ids
            .iter()
            .filter_map(|id| self.names.get(id).map(|name| (*id, name.clone())))
            .collect())
    }
}
