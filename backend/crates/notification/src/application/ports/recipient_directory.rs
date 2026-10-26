use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{Email, Phone};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipient {
    pub user_id: Uuid,
    pub name: String,
    pub email: Option<Email>,
    pub phone: Phone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberRecipient {
    pub recipient: Recipient,
    pub owner: bool,
}

#[async_trait]
pub trait RecipientDirectory: Send + Sync {
    async fn members(&self, company_id: Uuid) -> Result<Vec<MemberRecipient>, UseCaseError>;
    async fn owners(&self, company_id: Uuid) -> Result<Vec<Recipient>, UseCaseError>;
    async fn users(&self, ids: &[Uuid]) -> Result<Vec<Recipient>, UseCaseError>;
}
