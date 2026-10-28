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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantCompanyName {
    pub company_id: Uuid,
    pub name: String,
}

#[async_trait]
pub trait AssistantCompanyDirectory: Send + Sync {
    async fn companies_of(&self, user_id: Uuid) -> Result<Vec<AssistantCompany>, UseCaseError>;

    async fn company_names(
        &self,
        company_ids: &[Uuid],
    ) -> Result<Vec<AssistantCompanyName>, UseCaseError>;
}
