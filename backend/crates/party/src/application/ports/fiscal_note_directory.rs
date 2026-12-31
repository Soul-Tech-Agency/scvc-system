use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::Document;
use uuid::Uuid;

#[async_trait]
pub trait FiscalNoteDirectory: Send + Sync {
    /// Whether a note the company issued to this document still waits for SEFAZ's answer.
    async fn is_being_sent_to(
        &self,
        company_id: Uuid,
        document: &Document,
    ) -> Result<bool, UseCaseError>;
}
