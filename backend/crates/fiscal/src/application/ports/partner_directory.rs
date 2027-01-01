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

/// One CPF or CNPJ of a partner, with its own state registration and address (#139). A removed one
/// whose number was corrected has the `id` of the one in use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerDocument {
    pub id: Uuid,
    pub partner_id: Uuid,
    pub unit_name: Option<String>,
    pub document: Document,
    pub state_registration: Option<String>,
    pub address: Option<Address>,
    pub removed: bool,
}

#[async_trait]
pub trait PartnerDirectory: Send + Sync {
    async fn details(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<PartnerInfo>, UseCaseError>;

    /// Every document of the partners, the removed ones too, in the order of the screens.
    async fn documents(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
    ) -> Result<Vec<PartnerDocument>, UseCaseError>;

    async fn by_documents(
        &self,
        company_id: Uuid,
        documents: &[Document],
    ) -> Result<Vec<PartnerRef>, UseCaseError>;
}
