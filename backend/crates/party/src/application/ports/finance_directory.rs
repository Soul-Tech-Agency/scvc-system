use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartnerOpenItems {
    pub title: bool,
    pub contract: bool,
}

#[async_trait]
pub trait FinanceDirectory: Send + Sync {
    async fn partner_open_items(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<PartnerOpenItems, UseCaseError>;
}
