use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyLinkSummary {
    pub link_id: Uuid,
    pub grain_merchant_company_id: Uuid,
    pub grain_merchant_name: String,
    pub partner_id: Uuid,
    pub partner_removed: bool,
}

#[async_trait]
pub trait CompanyLinkDirectory: Send + Sync {
    async fn links_of_farm(
        &self,
        farm_company_id: Uuid,
    ) -> Result<Vec<CompanyLinkSummary>, UseCaseError>;

    /// Whether the link's partner still has the farm company's document.
    async fn partner_is_the_farm(
        &self,
        farm_company_id: Uuid,
        link: &CompanyLinkSummary,
    ) -> Result<bool, UseCaseError>;
}
