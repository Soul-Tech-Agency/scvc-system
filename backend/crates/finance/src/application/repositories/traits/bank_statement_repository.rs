use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::account::{Account, BankDetails};
use crate::enterprise::entities::bank_statement::BankStatement;
use crate::enterprise::value_objects::statement_mode::StatementMode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementAccount {
    pub account: Account,
    pub mode: StatementMode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedMatch {
    pub match_id: Uuid,
    pub posted_on: NaiveDate,
    pub total: i64,
    pub line_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatementWrite<T> {
    Done(T),
    PeriodClosed,
}

#[async_trait]
pub trait BankStatementRepository: Send + Sync {
    async fn account(
        &self,
        company_id: Uuid,
        account_id: Uuid,
    ) -> Result<Option<StatementAccount>, RepositoryError>;

    async fn bank_accounts(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<(Uuid, BankDetails)>, RepositoryError>;

    async fn find(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
    ) -> Result<Option<BankStatement>, RepositoryError>;

    async fn create(
        &self,
        statement: &BankStatement,
        content: &[u8],
        action: &ActionPerformed,
    ) -> Result<StatementWrite<()>, RepositoryError>;

    async fn replace(
        &self,
        statement: &BankStatement,
        content: &[u8],
        action: &ActionPerformed,
    ) -> Result<StatementWrite<Vec<DroppedMatch>>, RepositoryError>;

    async fn save_balance(
        &self,
        statement: &BankStatement,
        action: &ActionPerformed,
    ) -> Result<StatementWrite<()>, RepositoryError>;
}
