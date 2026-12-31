use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{CompanyKind, Document};
use uuid::Uuid;

#[async_trait]
pub trait CompanyDirectory: Send + Sync {
    async fn documents(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, Document>, UseCaseError>;

    async fn name(&self, company_id: Uuid) -> Result<Option<String>, UseCaseError>;

    async fn kind(&self, company_id: Uuid) -> Result<Option<CompanyKind>, UseCaseError>;
    async fn names(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError>;
}
