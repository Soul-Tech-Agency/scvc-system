use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

/// A contract a sale delivers to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaleContract {
    pub number: Option<String>,
    pub harvest_id: Uuid,
}

#[async_trait]
pub trait SaleDirectory: Send + Sync {
    async fn titles_by_movement(
        &self,
        company_id: Uuid,
        movement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Uuid>, UseCaseError>;

    /// The contracts of the sale in force each movement created; one without any is absent.
    async fn contracts_by_movement(
        &self,
        company_id: Uuid,
        movement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<SaleContract>>, UseCaseError>;
}
