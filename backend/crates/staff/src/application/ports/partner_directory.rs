use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{PartnerType, Phone};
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

    /// The main phone of the partner's register; `None` when it has none, or he was removed.
    async fn phone(&self, company_id: Uuid, id: Uuid) -> Result<Option<Phone>, UseCaseError>;
}
