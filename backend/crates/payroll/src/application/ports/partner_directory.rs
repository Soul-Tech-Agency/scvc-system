use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryPartner {
    pub id: Uuid,
    pub document: String,
    pub name: String,
}

#[async_trait]
pub trait PartnerDirectory: Send + Sync {
    async fn find_by_documents(
        &self,
        company_id: Uuid,
        documents: &[String],
    ) -> Result<Vec<DirectoryPartner>, UseCaseError>;

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError>;

    /// The names of the partners, among `ids`, registered with a CNPJ.
    async fn company_names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError>;
}
