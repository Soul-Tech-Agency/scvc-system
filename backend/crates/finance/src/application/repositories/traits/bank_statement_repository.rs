use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::account::{Account, BankDetails};
use crate::enterprise::entities::bank_statement::BankStatement;
use crate::enterprise::statement::month_close::MonthCloseCause;
use crate::enterprise::statement::reconcile::{Exclusion, ManualMatch};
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
    NotExpected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemOrigin {
    Manual,
    Settlement,
    Transfer,
    Intercompany,
    CardBill,
    CardRefund,
    CreditReturn,
}

impl SystemOrigin {
    pub fn as_str(&self) -> &'static str {
        match self {
            SystemOrigin::Manual => "manual",
            SystemOrigin::Settlement => "settlement",
            SystemOrigin::Transfer => "transfer",
            SystemOrigin::Intercompany => "intercompany",
            SystemOrigin::CardBill => "card_bill",
            SystemOrigin::CardRefund => "card_refund",
            SystemOrigin::CreditReturn => "credit_return",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemEntry {
    pub id: Uuid,
    pub occurred_on: NaiveDate,
    pub amount: i64,
    pub origin: SystemOrigin,
    pub description: String,
    pub category_name: Option<String>,
    pub counterpart_account_id: Option<Uuid>,
    pub counterpart_account_name: Option<String>,
    pub title_id: Option<Uuid>,
    pub partner_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloseRecord {
    pub id: Uuid,
    pub month: NaiveDate,
    pub closed_by: Uuid,
    pub closed_at: DateTime<Utc>,
    pub system_balance: i64,
    pub compared_balance: i64,
    pub compared_source: String,
    pub reopened: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveMonthClose {
    pub month: NaiveDate,
    pub cause: MonthCloseCause,
    pub closed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PeriodRecord {
    pub first_close_month: Option<NaiveDate>,
    pub last_live_close: Option<NaiveDate>,
    pub closes: Vec<CloseRecord>,
    pub month_closes: Vec<LiveMonthClose>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pick {
    pub id: Uuid,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMatch {
    pub id: Uuid,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub lines: Vec<Pick>,
    pub transactions: Vec<Pick>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewExclusion {
    pub line: Pick,
    pub transaction: Pick,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchWrite {
    Written,
    AlreadyMatched,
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

    async fn find_header(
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

    async fn system_side(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
        limit: usize,
    ) -> Result<Vec<SystemEntry>, RepositoryError>;

    async fn system_balance(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        as_of: NaiveDate,
    ) -> Result<i64, RepositoryError>;

    async fn manual_matches(
        &self,
        company_id: Uuid,
        statement_id: Uuid,
    ) -> Result<Vec<ManualMatch>, RepositoryError>;

    async fn exclusions(
        &self,
        company_id: Uuid,
        statement_id: Uuid,
    ) -> Result<Vec<Exclusion>, RepositoryError>;

    async fn period_record(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
    ) -> Result<PeriodRecord, RepositoryError>;

    async fn create_match(
        &self,
        statement: &BankStatement,
        new: &NewMatch,
        action: &ActionPerformed,
    ) -> Result<StatementWrite<MatchWrite>, RepositoryError>;

    /// Its pairs are excluded too, or an equal date and value would match again by itself.
    async fn remove_match(
        &self,
        statement: &BankStatement,
        match_id: Uuid,
        by: Uuid,
        at: DateTime<Utc>,
        action: &ActionPerformed,
    ) -> Result<StatementWrite<bool>, RepositoryError>;

    async fn exclude(
        &self,
        statement: &BankStatement,
        exclusion: &NewExclusion,
        action: &ActionPerformed,
    ) -> Result<StatementWrite<MatchWrite>, RepositoryError>;
}
