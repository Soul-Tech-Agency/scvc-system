use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{CompanyKind, Document};
use uuid::Uuid;

use crate::application::ports::company_directory::CompanyDirectory;

#[derive(Default)]
pub struct FakeCompanyDirectory {
    documents: HashMap<Uuid, Document>,
    farms: HashSet<Uuid>,
    names: HashMap<Uuid, String>,
}

impl FakeCompanyDirectory {
    pub fn farm(mut self, company_id: Uuid) -> Self {
        self.farms.insert(company_id);
        self
    }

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

    async fn name(&self, company_id: Uuid) -> Result<Option<String>, UseCaseError> {
        Ok(self
            .documents
            .get(&company_id)
            .map(|document| format!("Empresa {}", document.as_str())))
    }

    async fn kind(&self, company_id: Uuid) -> Result<Option<CompanyKind>, UseCaseError> {
        Ok(Some(if self.farms.contains(&company_id) {
            CompanyKind::Farm
        } else {
            CompanyKind::GrainMerchant
        }))
    }

    async fn names(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(ids
            .iter()
            .filter_map(|id| self.names.get(id).map(|name| (*id, name.clone())))
            .collect())
    }
}
