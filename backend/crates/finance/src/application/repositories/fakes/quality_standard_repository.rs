use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use super::FakeFinance;
use crate::application::repositories::traits::quality_standard_repository::QualityStandardRepository;
use crate::enterprise::entities::quality_standard::{QualityItems, QualityStandard};

#[async_trait]
impl QualityStandardRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        product_id: Uuid,
    ) -> Result<Option<QualityStandard>, RepositoryError> {
        Ok(self
            .state()
            .quality_standards
            .iter()
            .find(|standard| {
                standard.company_id() == company_id && standard.product_id() == product_id
            })
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        product_id: Option<Uuid>,
    ) -> Result<Vec<QualityStandard>, RepositoryError> {
        Ok(self
            .state()
            .quality_standards
            .iter()
            .filter(|standard| {
                standard.company_id() == company_id
                    && product_id.is_none_or(|product_id| standard.product_id() == product_id)
            })
            .cloned()
            .collect())
    }

    async fn of_contracts(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, QualityItems>, RepositoryError> {
        Ok(self
            .state()
            .contract_qualities
            .iter()
            .filter(|quality| {
                quality.company_id() == company_id && contract_ids.contains(&quality.contract_id())
            })
            .map(|quality| (quality.contract_id(), quality.items().clone()))
            .collect())
    }
}
