use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

pub fn company_folder(company_id: Uuid) -> String {
    format!("printable_forms/{company_id}/")
}

pub fn pdf_key(company_id: Uuid, file_id: Uuid) -> String {
    format!("{}{file_id}", company_folder(company_id))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPdf {
    pub sha256: Vec<u8>,
    pub size: i64,
}

#[async_trait]
pub trait PdfStore: Send + Sync {
    async fn put(&self, key: &str, pdf: Vec<u8>) -> Result<StoredPdf, UseCaseError>;

    async fn get(&self, key: &str) -> Result<Option<Vec<u8>>, UseCaseError>;

    async fn delete_prefix(&self, prefix: &str) -> Result<u64, UseCaseError>;
}
