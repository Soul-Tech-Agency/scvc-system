use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use uuid::Uuid;

use crate::enterprise::statement::close_check::ComparedSource;
use crate::enterprise::statement::reconcile::Exclusion;
use crate::enterprise::value_objects::reopen_reason::ReopenReason;
use crate::enterprise::value_objects::statement_mode::StatementMode;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CloseSettings {
    pub statement_mode: Option<StatementMode>,
    pub first_close_month: Option<NaiveDate>,
    pub version: i64,
    pub last_closed_month: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloseSettingsChange {
    pub company_id: Uuid,
    pub account_id: Uuid,
    pub statement_mode: StatementMode,
    pub first_close_month: Option<NaiveDate>,
    pub version: i64,
    pub leaves_statement: bool,
    pub updated_by: Uuid,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsWrite {
    Saved,
    Closed,
    Statement(NaiveDate),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementStamp {
    pub id: Uuid,
    pub version: i64,
    pub sha256: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloseSnapshot {
    pub statement_mode: StatementMode,
    pub first_close_month: Option<NaiveDate>,
    pub previous_closed: bool,
    pub statement: Option<StatementStamp>,
    pub entries: Vec<(Uuid, NaiveDate, i64)>,
    pub manual_matches: Vec<Uuid>,
    pub exclusions: Vec<Exclusion>,
    pub system_balance: i64,
}

impl CloseSnapshot {
    pub fn sorted(mut self) -> Self {
        self.entries.sort_by_key(|(id, _, _)| *id);
        self.manual_matches.sort();
        self.exclusions
            .sort_by_key(|exclusion| (exclusion.line_id, exclusion.transaction_id));
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAccountClose {
    pub id: Uuid,
    pub company_id: Uuid,
    pub account_id: Uuid,
    pub month: NaiveDate,
    pub closed_by: Uuid,
    pub closed_at: DateTime<Utc>,
    pub system_balance: i64,
    pub compared_balance: i64,
    pub compared_source: ComparedSource,
    pub statement_id: Option<Uuid>,
    pub statement_sha256: Option<[u8; 32]>,
    pub matched_lines: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonthCloseIntent {
    pub id: Uuid,
    pub action: ActionPerformed,
    pub events: Vec<EventEnvelope>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseWrite {
    Closed,
    ClosedWithMonth,
    AlreadyClosed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeriodCloseRef {
    pub id: Uuid,
    pub month: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReopenSet {
    pub account: Vec<PeriodCloseRef>,
    pub company: Vec<PeriodCloseRef>,
}

impl ReopenSet {
    pub fn closes(&self, month: NaiveDate) -> bool {
        self.account.iter().any(|close| close.month == month)
    }

    pub fn account_months(&self) -> Vec<NaiveDate> {
        self.account.iter().map(|close| close.month).collect()
    }

    pub fn company_months(&self) -> Vec<NaiveDate> {
        self.company.iter().map(|close| close.month).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountReopen {
    pub company_id: Uuid,
    pub account_id: Uuid,
    pub month: NaiveDate,
    pub reopened_by: Uuid,
    pub reopened_at: DateTime<Utc>,
    pub reason: ReopenReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReopenWrite {
    Reopened,
    NotClosed,
}

#[async_trait]
pub trait PeriodCloseRepository: Send + Sync {
    /// ADR 0053 D7: what the printed bill of the month must show; `None` for an account without
    /// bills. A close compared by bill is checked against it again under the card's lock.
    async fn bill_figure(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
    ) -> Result<Option<i64>, RepositoryError>;

    async fn close_settings(
        &self,
        company_id: Uuid,
        account_id: Uuid,
    ) -> Result<CloseSettings, RepositoryError>;

    async fn save_close_settings(
        &self,
        change: &CloseSettingsChange,
        action: &ActionPerformed,
    ) -> Result<SettingsWrite, RepositoryError>;

    async fn close_period(
        &self,
        close: &NewAccountClose,
        expected: &CloseSnapshot,
        month: &MonthCloseIntent,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<CloseWrite, RepositoryError>;

    async fn reopen_set(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
    ) -> Result<ReopenSet, RepositoryError>;

    async fn reopen_period(
        &self,
        reopen: &AccountReopen,
        expected: &ReopenSet,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<ReopenWrite, RepositoryError>;
}
