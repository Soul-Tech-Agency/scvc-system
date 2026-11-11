use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{Address, Document};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerInfo {
    pub id: Uuid,
    pub name: String,
    /// `None` when the partner was registered without a CPF/CNPJ (ADR 0026).
    pub document: Option<Document>,
    pub state_registration: Option<String>,
    pub address: Option<Address>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerRef {
    pub id: Uuid,
    pub name: String,
    pub document: Document,
    pub removed: bool,
}

#[async_trait]
pub trait PartnerDirectory: Send + Sync {
    async fn details(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<PartnerInfo>, UseCaseError>;

    async fn by_documents(
        &self,
        company_id: Uuid,
        documents: &[Document],
    ) -> Result<Vec<PartnerRef>, UseCaseError>;
}
