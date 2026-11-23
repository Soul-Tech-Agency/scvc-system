use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::Outcome;
use crate::enterprise::entities::Account;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AccountView {
    pub(crate) account: Account,
    pub(crate) balance: i64,
    pub(crate) has_transactions: bool,
}

#[async_trait]
pub(crate) trait AccountRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AccountView>, RepositoryError>;
    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AccountView>, RepositoryError>;
    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<AccountView>, RepositoryError>;
    async fn register(
        &self,
        account: &Account,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn update(
        &self,
        account: &Account,
        opening_changed: bool,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn remove(
        &self,
        account: &Account,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn purge(
        &self,
        account: &Account,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
}
