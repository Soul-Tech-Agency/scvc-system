use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::Outcome;
use crate::enterprise::entities::Transaction;
use crate::enterprise::value_objects::{CashDirection, TransactionOrigin};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct TransactionFilter {
    pub(crate) account_id: Option<Uuid>,
    pub(crate) from: Option<NaiveDate>,
    pub(crate) to: Option<NaiveDate>,
    pub(crate) direction: Option<CashDirection>,
    pub(crate) category_id: Option<Uuid>,
}

#[async_trait]
pub(crate) trait TransactionRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Transaction>, RepositoryError>;
    async fn find_by_origin(
        &self,
        company_id: Uuid,
        origin: TransactionOrigin,
    ) -> Result<Vec<Transaction>, RepositoryError>;
    async fn list(
        &self,
        company_id: Uuid,
        filter: &TransactionFilter,
        page: &PageRequest,
    ) -> Result<Page<Transaction>, RepositoryError>;
    async fn register(
        &self,
        transactions: &[Transaction],
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn remove(
        &self,
        transactions: &[Transaction],
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
}
