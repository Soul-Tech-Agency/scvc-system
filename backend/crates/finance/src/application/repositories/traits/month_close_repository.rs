use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use uuid::Uuid;

use crate::enterprise::statement::month_close::{AccountTimeline, MonthCloseCause};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::reopen_reason::ReopenReason;
use crate::enterprise::value_objects::statement_mode::StatementMode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthAccount {
    pub id: Uuid,
    pub name: String,
    pub kind: AccountKind,
    pub mode: StatementMode,
    pub removed: bool,
    pub timeline: AccountTimeline,
    pub settings_version: i64,
    pub last_closed_month: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReopenEntry {
    pub by: Uuid,
    pub at: DateTime<Utc>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountCloseEntry {
    pub id: Uuid,
    pub account_id: Uuid,
    pub month: NaiveDate,
    pub closed_by: Uuid,
    pub closed_at: DateTime<Utc>,
    pub reopen: Option<ReopenEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthCloseEntry {
    pub id: Uuid,
    pub month: NaiveDate,
    pub closed_by: Uuid,
    pub closed_at: DateTime<Utc>,
    pub cause: MonthCloseCause,
    pub reopen: Option<ReopenEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthMarkEntry {
    pub month_close_id: Uuid,
    pub month: NaiveDate,
    pub invoice_id: Uuid,
    pub invoice_number: Option<i64>,
    pub occurred_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MonthsRecord {
    pub accounts: Vec<MonthAccount>,
    pub account_closes: Vec<AccountCloseEntry>,
    pub month_closes: Vec<MonthCloseEntry>,
    pub marks: Vec<MonthMarkEntry>,
}

impl MonthsRecord {
    /// The marks on a month close that was not reopened.
    pub fn live_marks(&self) -> impl Iterator<Item = &MonthMarkEntry> {
        self.marks.iter().filter(|mark| {
            self.month_closes
                .iter()
                .any(|close| close.id == mark.month_close_id && close.reopen.is_none())
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMonthClose {
    pub id: Uuid,
    pub company_id: Uuid,
    pub month: NaiveDate,
    pub closed_by: Uuid,
    pub closed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MonthCloseWrite {
    Closed,
    AlreadyClosed,
    OpenAccounts(Vec<(Uuid, String)>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthReopen {
    pub id: Uuid,
    pub company_id: Uuid,
    pub month: NaiveDate,
    pub reopened_by: Uuid,
    pub reopened_at: DateTime<Utc>,
    pub reason: ReopenReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonthReopenWrite {
    Reopened,
    NotClosed,
}

#[async_trait]
pub trait MonthCloseRepository: Send + Sync {
    async fn record(
        &self,
        company_id: Uuid,
        from: NaiveDate,
    ) -> Result<MonthsRecord, RepositoryError>;

    async fn close_month(
        &self,
        close: &NewMonthClose,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<MonthCloseWrite, RepositoryError>;

    async fn reopen_month(
        &self,
        reopen: &MonthReopen,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<MonthReopenWrite, RepositoryError>;
}
