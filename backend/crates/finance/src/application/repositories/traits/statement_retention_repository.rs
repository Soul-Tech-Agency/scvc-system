use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurgedStatement {
    pub id: Uuid,
    pub company_id: Uuid,
    pub account_id: Uuid,
    pub month: NaiveDate,
    pub sha256: Vec<u8>,
    pub line_count: usize,
    pub retain_until: NaiveDate,
}

pub type StatementPurgeAction<'a> = dyn Fn(&PurgedStatement) -> ActionPerformed + Send + Sync + 'a;

#[async_trait]
pub trait StatementRetentionRepository: Send + Sync {
    async fn purge_expired(
        &self,
        today: NaiveDate,
        limit: usize,
        action: &StatementPurgeAction<'_>,
    ) -> Result<Vec<PurgedStatement>, RepositoryError>;
}
