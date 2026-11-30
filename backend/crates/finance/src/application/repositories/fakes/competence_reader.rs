use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use super::FakeFinance;
use crate::application::repositories::traits::competence_reader::CompetenceReader;
use crate::enterprise::value_objects::competence::{Resolved, resolve};

#[async_trait]
impl CompetenceReader for FakeFinance {
    async fn resolve(
        &self,
        company_id: Uuid,
        purchase_id: Uuid,
        today: NaiveDate,
    ) -> Result<Resolved, RepositoryError> {
        let state = self.state();
        let Some(purchase) = state
            .purchases
            .iter()
            .find(|purchase| purchase.company_id() == company_id && purchase.id() == purchase_id)
        else {
            return Err(RepositoryError::Conflict("finance.purchases".to_string()));
        };
        let (fiscal, documents) = state
            .competence_sources
            .get(&purchase_id)
            .cloned()
            .unwrap_or_default();
        Ok(resolve(purchase.purchased_on(), today, &fiscal, &documents))
    }
}
