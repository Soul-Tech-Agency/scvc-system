use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::enterprise::statement::month_close::{AccountTimeline, MonthCloseCause};
use crate::enterprise::value_objects::account_kind::AccountKind;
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

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MonthsRecord {
    pub accounts: Vec<MonthAccount>,
    pub account_closes: Vec<AccountCloseEntry>,
    pub month_closes: Vec<MonthCloseEntry>,
}

#[async_trait]
pub trait MonthCloseRepository: Send + Sync {
    async fn record(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<MonthsRecord, RepositoryError>;
}
