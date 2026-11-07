use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::nfe::AccessKey;
use uuid::Uuid;

use crate::application::ports::document_directory::{AttachedDocument, DocumentDirectory};

#[derive(Default)]
pub struct FakeDocumentDirectory {
    documents: Vec<(Uuid, AttachedDocument)>,
    failing_for: Vec<Uuid>,
}

impl FakeDocumentDirectory {
    pub fn with(mut self, company_id: Uuid, document: AttachedDocument) -> Self {
        self.documents.push((company_id, document));
        self
    }

    /// Answers a gateway error for this company, as the S5 adapter does until wired.
    pub fn failing_for(mut self, company_id: Uuid) -> Self {
        self.failing_for.push(company_id);
        self
    }
}

#[async_trait]
impl DocumentDirectory for FakeDocumentDirectory {
    async fn by_access_key(
        &self,
        company_id: Uuid,
        keys: &[AccessKey],
    ) -> Result<Vec<AttachedDocument>, UseCaseError> {
        if self.failing_for.contains(&company_id) {
            return Err(UseCaseError::NotFound("document_directory"));
        }
        Ok(self
            .documents
            .iter()
            .filter(|(company, document)| {
                *company == company_id && keys.contains(&document.access_key)
            })
            .map(|(_, document)| document.clone())
            .collect())
    }
}
