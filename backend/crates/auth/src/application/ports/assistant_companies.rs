use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantCompany {
    pub company_id: Uuid,
    pub name: String,
    pub owner: bool,
    pub assistant_enabled: bool,
}

#[async_trait]
pub trait AssistantCompanyDirectory: Send + Sync {
    async fn companies_of(&self, user_id: Uuid) -> Result<Vec<AssistantCompany>, UseCaseError>;
}
