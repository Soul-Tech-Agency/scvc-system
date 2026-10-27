use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::company_link::CompanyLink;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyLinkView {
    pub link: CompanyLink,
    pub farm_name: String,
    pub grain_merchant_name: String,
    pub partner_name: String,
    pub partner_removed: bool,
}

#[async_trait]
pub trait CompanyLinkRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CompanyLinkView>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<CompanyLinkView>, RepositoryError>;

    async fn exists(
        &self,
        farm_company_id: Uuid,
        grain_merchant_company_id: Uuid,
    ) -> Result<bool, RepositoryError>;

    async fn register(
        &self,
        link: &CompanyLink,
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError>;

    async fn remove(
        &self,
        link: &CompanyLink,
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError>;
}
