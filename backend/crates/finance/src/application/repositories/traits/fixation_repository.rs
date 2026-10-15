use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::fixation::Fixation;

#[async_trait]
pub trait FixationRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Fixation>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Fixation>, RepositoryError>;

    async fn of_contract(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Fixation>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        contract_id: Option<Uuid>,
        page: &PageRequest,
    ) -> Result<Page<Fixation>, RepositoryError>;

    async fn used(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, RepositoryError>;
}
