use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::transaction::Transaction;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::period::DatePeriod;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransactionEntry {
    pub transaction: Transaction,
    pub balance_after: i64,
    pub category_id: Option<Uuid>,
    pub title_id: Option<Uuid>,
    pub counterpart_account_id: Option<Uuid>,
    /// The money of a reversed payment kept as the customer's credit: no longer of its bill's
    /// category.
    pub customer_credit: bool,
    /// It shows a person's pay to who may not see it: only with `TransactionFilter::hide_pay`.
    pub payroll_hidden: bool,
    pub advance: Option<EntryAdvance>,
}

/// The live advance on a contract an entry is the money of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryAdvance {
    pub contract_id: Uuid,
    pub linked: bool,
}

/// An entry that may be linked to a contract as its advance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvanceSearch {
    pub direction: CashDirection,
    /// In the description, or `amount` in its place.
    pub text: Option<String>,
    pub amount: Option<i64>,
    pub id: Option<Uuid>,
}

/// An account's balance at the start and at the end of a listed period (#111 AC-8c, F-5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeriodBalance {
    pub account_id: Uuid,
    pub account_name: String,
    pub opening: i64,
    pub closing: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TransactionFilter {
    pub account_id: Option<Uuid>,
    pub period: DatePeriod,
    pub direction: Option<CashDirection>,
    pub category_id: Option<Uuid>,
    pub planting_id: Option<Uuid>,
    /// Also the manual entries and the transfers that were reversed, each counting as zero.
    pub reversed: bool,
    /// Marks each entry that shows a person's pay (#158). `category_id` and `planting_id` don't find
    /// one: that would tell which it is.
    pub hide_pay: bool,
}

#[async_trait]
pub trait TransactionRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Transaction>, RepositoryError>;

    async fn entry(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TransactionEntry>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TransactionFilter,
        page: &PageRequest,
    ) -> Result<Page<TransactionEntry>, RepositoryError>;

    /// Typed by hand in a bank or cash account, live, of no person's pay, and not yet the money of an
    /// advance or of its return; the newest first.
    async fn linkable_as_advance(
        &self,
        company_id: Uuid,
        search: &AdvanceSearch,
        page: &PageRequest,
    ) -> Result<Page<Transaction>, RepositoryError>;

    async fn period_balances(
        &self,
        company_id: Uuid,
        account_id: Option<Uuid>,
        period: &DatePeriod,
    ) -> Result<Vec<PeriodBalance>, RepositoryError>;

    async fn of_transfer(
        &self,
        company_id: Uuid,
        transfer_id: Uuid,
    ) -> Result<Vec<Transaction>, RepositoryError>;

    async fn of_settlement(
        &self,
        company_id: Uuid,
        settlement_id: Uuid,
    ) -> Result<Option<Transaction>, RepositoryError>;
}
