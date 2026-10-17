use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::enterprise::entities::quality_standard::{QualityItems, QualityStandard};

#[async_trait]
pub trait QualityStandardRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        product_id: Uuid,
    ) -> Result<Option<QualityStandard>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        product_id: Option<Uuid>,
    ) -> Result<Vec<QualityStandard>, RepositoryError>;

    async fn of_contracts(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, QualityItems>, RepositoryError>;
}
