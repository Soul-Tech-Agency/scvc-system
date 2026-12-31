use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::PartnerType;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryPartner {
    pub name: String,
    pub document: Option<String>,
    pub types: Vec<PartnerType>,
}

#[async_trait]
pub trait PartnerDirectory: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DirectoryPartner>, UseCaseError>;
}
