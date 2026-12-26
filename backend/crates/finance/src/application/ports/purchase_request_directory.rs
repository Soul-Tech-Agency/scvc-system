use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseRequestInfo {
    pub id: Uuid,
    pub number: String,
    pub status: String,
    pub item: String,
    pub version: i64,
}

impl PurchaseRequestInfo {
    pub fn is_bought(&self) -> bool {
        self.status == "bought"
    }
}

#[async_trait]
pub trait PurchaseRequestDirectory: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<PurchaseRequestInfo>, UseCaseError>;
}
