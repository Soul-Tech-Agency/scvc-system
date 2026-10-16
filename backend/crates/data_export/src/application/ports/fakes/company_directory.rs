use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use shared_kernel::{RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::company_directory::CompanyDirectory;

#[derive(Default)]
pub struct FakeCompanyDirectory {
    documents: Mutex<HashMap<Uuid, String>>,
    failing: AtomicBool,
}

impl FakeCompanyDirectory {
    pub fn with(company_id: Uuid, document: &str) -> Self {
        let directory = Self::default();
        directory.add(company_id, document);
        directory
    }

    pub fn fail(&self, failing: bool) {
        self.failing.store(failing, Ordering::SeqCst);
    }

    pub fn add(&self, company_id: Uuid, document: &str) {
        self.documents
            .lock()
            .unwrap()
            .insert(company_id, document.to_string());
    }
}

#[async_trait]
impl CompanyDirectory for FakeCompanyDirectory {
    async fn document(&self, company_id: Uuid) -> Result<Option<String>, UseCaseError> {
        if self.failing.load(Ordering::SeqCst) {
            return Err(UseCaseError::Repository(RepositoryError::Unexpected(
                "the company directory is down".into(),
            )));
        }
        Ok(self.documents.lock().unwrap().get(&company_id).cloned())
    }
}
