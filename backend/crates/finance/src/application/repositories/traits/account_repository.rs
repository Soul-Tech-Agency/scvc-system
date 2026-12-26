use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::account::Account;
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::statement_mode::StatementMode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountCloseView {
    pub setting: Option<StatementMode>,
    pub statement_mode: StatementMode,
    pub first_close_month: Option<NaiveDate>,
    pub version: i64,
    pub last_closed_month: Option<NaiveDate>,
}

impl AccountCloseView {
    pub fn default_for(kind: AccountKind) -> Self {
        Self {
            setting: None,
            statement_mode: StatementMode::of(kind, None),
            first_close_month: None,
            version: 0,
            last_closed_month: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountView {
    pub account: Account,
    pub balance: i64,
    pub has_transactions: bool,
    /// The account of a credit card with bills (ADR 0053).
    pub has_bills: bool,
    pub close: AccountCloseView,
}

/// ADR 0053 D11: a card with bills counts by what it owes, never in the accounts' balance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AccountTotals {
    pub balance: i64,
    pub cards_owed: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovedAccountView {
    pub view: AccountView,
    pub shared: bool,
}

#[async_trait]
pub trait AccountRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Account>, RepositoryError>;

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Account>, RepositoryError>;

    async fn view(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AccountView>, RepositoryError>;

    /// The accounts not removed, by name; all of them, or only those of `kind`.
    async fn list(
        &self,
        company_id: Uuid,
        kind: Option<AccountKind>,
        page: &PageRequest,
    ) -> Result<Page<AccountView>, RepositoryError>;

    async fn totals(&self, company_id: Uuid) -> Result<AccountTotals, RepositoryError>;

    async fn view_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AccountView>, RepositoryError>;

    async fn list_removed(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<RemovedAccountView>, RepositoryError>;

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, RepositoryError>;

    async fn has_transactions(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError>;

    async fn first_transaction_on(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<NaiveDate>, RepositoryError>;

    /// ADR 0045 R2.1: the last live closed month of each of these accounts that has one.
    async fn closed_through(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, NaiveDate>, RepositoryError>;

    /// Which of these accounts are removed, or were removed and restored at least once.
    async fn ever_removed_among(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Uuid>, RepositoryError>;

    /// ADR 0045 R9.3: the company's months with a live month close, from `from`'s month on, in
    /// ascending order.
    async fn live_month_closes(
        &self,
        company_id: Uuid,
        from: NaiveDate,
    ) -> Result<Vec<NaiveDate>, RepositoryError>;

    /// By another account or card of the company, neither removed (ADR 0053 D2).
    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;
}
