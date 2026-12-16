use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[async_trait]
pub trait PartnerDirectory: Send + Sync {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError>;

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError>;

    /// The company's partners whose name contains the term (removed ones
    /// included), the first `limit` by name. Until `app` answers it, none.
    async fn search_ids(
        &self,
        _company_id: Uuid,
        _term: &str,
        _limit: u32,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(Vec::new())
    }
}
