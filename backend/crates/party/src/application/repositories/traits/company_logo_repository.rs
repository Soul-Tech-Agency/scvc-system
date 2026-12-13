use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::enterprise::entities::company_logo::CompanyLogo;

#[async_trait]
pub trait CompanyLogoRepository: Send + Sync {
    async fn find_many(&self, company_ids: &[Uuid]) -> Result<Vec<CompanyLogo>, RepositoryError>;
}
