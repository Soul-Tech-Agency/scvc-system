use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{Email, Phone};
use uuid::Uuid;

pub struct MemberRecipient {
    pub user_id: Uuid,
    pub name: String,
    pub email: Email,
    pub phone: Phone,
    pub owner: bool,
}

pub struct UserRecipient {
    pub user_id: Uuid,
    pub name: String,
    pub email: Email,
    pub phone: Phone,
}

#[async_trait]
pub trait RecipientDirectory: Send + Sync {
    async fn members(&self, company_id: Uuid) -> Result<Vec<MemberRecipient>, UseCaseError>;
    async fn users(&self, ids: &[Uuid]) -> Result<Vec<UserRecipient>, UseCaseError>;
}
