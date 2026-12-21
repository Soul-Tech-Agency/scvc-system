use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[async_trait]
pub trait HarvestCatalog: Send + Sync {
    async fn exists(&self, company_id: Uuid, harvest_id: Uuid) -> Result<bool, UseCaseError>;

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError>;

    /// The harvest `inventory` picks for a movement of the product at `at`
    /// (`Some(None)`: sem safra), or `None` when it cannot be told. Until
    /// `app` answers it, every answer is `None`.
    async fn harvest_at(
        &self,
        _company_id: Uuid,
        _product_id: Uuid,
        _at: DateTime<Utc>,
    ) -> Result<Option<Option<Uuid>>, UseCaseError> {
        Ok(None)
    }
}
