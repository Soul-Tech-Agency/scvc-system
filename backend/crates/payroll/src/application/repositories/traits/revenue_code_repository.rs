use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::revenue_code::RevenueCode;

pub const CODE_EXISTS: &str = "revenue_codes_key";

#[async_trait]
pub trait RevenueCodeRepository: Send + Sync {
    async fn list(&self, company_id: Uuid) -> Result<Vec<RevenueCode>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<RevenueCode>, RepositoryError>;

    async fn register(
        &self,
        code: &RevenueCode,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(
        &self,
        code: &RevenueCode,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
