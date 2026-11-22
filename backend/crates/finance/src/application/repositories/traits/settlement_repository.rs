use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::Outcome;
use crate::enterprise::entities::{Settlement, Title, Transaction};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SettlementFilter {
    pub(crate) title_id: Option<Uuid>,
    pub(crate) account_id: Option<Uuid>,
    pub(crate) from: Option<NaiveDate>,
    pub(crate) to: Option<NaiveDate>,
}

#[async_trait]
pub(crate) trait SettlementRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid)
    -> Result<Option<Settlement>, RepositoryError>;
    async fn list(
        &self,
        company_id: Uuid,
        filter: &SettlementFilter,
        page: &PageRequest,
    ) -> Result<Page<Settlement>, RepositoryError>;
    async fn register(
        &self,
        settlement: &Settlement,
        transaction: &Transaction,
        title: &Title,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn remove(
        &self,
        settlement: &Settlement,
        transaction: Option<&Transaction>,
        title: &Title,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
}
