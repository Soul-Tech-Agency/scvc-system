use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{Address, Document};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerInfo {
    pub id: Uuid,
    pub name: String,
    pub document: Document,
    pub state_registration: Option<String>,
    pub address: Option<Address>,
}

#[async_trait]
pub trait PartnerDirectory: Send + Sync {
    async fn details(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<PartnerInfo>, UseCaseError>;
}
