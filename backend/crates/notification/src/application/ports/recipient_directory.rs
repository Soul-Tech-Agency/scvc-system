use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{Email, Phone};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipient {
    pub user_id: Uuid,
    pub name: String,
    pub email: Option<Email>,
    pub email_proven: bool,
    pub phone: Phone,
    pub phone_proven: bool,
}

impl Recipient {
    pub fn usable_email(&self) -> Option<&Email> {
        self.email.as_ref().filter(|_| self.email_proven)
    }

    pub fn usable_phone(&self) -> Option<&Phone> {
        self.phone_proven.then_some(&self.phone)
    }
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

    /// `None` when the company isn't found: the notice goes out without its name.
    async fn company_name(&self, _company_id: Uuid) -> Result<Option<String>, UseCaseError> {
        Ok(None)
    }
}
