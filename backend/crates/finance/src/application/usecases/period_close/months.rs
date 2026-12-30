use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use chrono::{DateTime, Datelike, Months, NaiveDate, Utc};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::month_close_repository::{
    MonthAccount, MonthCloseRepository, MonthMarkEntry, MonthsRecord,
};
use crate::application::usecases::bank_statement::ACCOUNT_READ;
use crate::application::usecases::bank_statement::reconciliation::{
    Balances, MonthAccountInput, ReconciliationReader, ReopenPreview,
};
use crate::application::usecases::invalid;
use crate::enterprise::entities::bank_statement::first_day;
use crate::enterprise::statement::close_check::{AccountState, CloseBlock};
use crate::enterprise::statement::month_close::{
    MonthState, STOCK_LOCK_ACTIVE, oldest_closable_month,
};
use crate::enterprise::value_objects::calendar::today;

pub const FIRST_YEAR: i32 = 2000;
pub const LAST_YEAR: i32 = 2100;

pub(crate) fn checked_month(month: NaiveDate) -> Result<NaiveDate, UseCaseError> {
    checked_month_of("month", month)
}

pub(crate) fn checked_month_of(
    field: &'static str,
    month: NaiveDate,
) -> Result<NaiveDate, UseCaseError> {
    if (FIRST_YEAR..=LAST_YEAR).contains(&month.year()) {
        Ok(first_day(month))
    } else {
        Err(invalid(
            field,
            &format!("Informe um mês entre {FIRST_YEAR} e {LAST_YEAR}."),
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthSummary {
    pub month: NaiveDate,
    pub state: MonthState,
    pub changed_after_close: bool,
    pub required_accounts: usize,
    pub closed_accounts: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthStatementView {
    pub uploaded_at: DateTime<Utc>,
    pub uploaded_by_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthLiveClose {
    pub id: Uuid,
    pub closed_at: DateTime<Utc>,
    pub closed_by_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthAccountView {
    pub account: MonthAccount,
    pub required: bool,
    pub state: AccountState,
    pub statement: Option<MonthStatementView>,
    pub balances: Balances,
    pub difference: Option<i64>,
    pub close: Option<MonthLiveClose>,
    pub can_close: Option<Result<(), CloseBlock>>,
    pub reopen_preview: Option<ReopenPreview>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryKind {
    AccountClosed,
    AccountReopened,
    MonthClosed,
    MonthReopened,
    ChangedAfterClose,
}

impl HistoryKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            HistoryKind::AccountClosed => "account_closed",
            HistoryKind::AccountReopened => "account_reopened",
            HistoryKind::MonthClosed => "month_closed",
            HistoryKind::MonthReopened => "month_reopened",
            HistoryKind::ChangedAfterClose => "changed_after_close",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub kind: HistoryKind,
    pub at: DateTime<Utc>,
    pub by_name: Option<String>,
    pub account_name: Option<String>,
    pub reason: Option<String>,
    pub invoice_number: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthDetail {
    pub month: NaiveDate,
    pub state: MonthState,
    pub changed_after_close: bool,
    pub marks: Vec<MonthMarkEntry>,
    pub closed_at: Option<DateTime<Utc>>,
    pub closed_by_name: Option<String>,
    pub stock_locked: bool,
    pub accounts: Vec<MonthAccountView>,
    pub history: Vec<HistoryEntry>,
    pub owner_count: u32,
}

fn sees_reasons(actor: &Actor) -> bool {
    actor.caller().user_id().is_some() && actor.caller().assistant_connection_id().is_none()
}

fn month_state(record: &MonthsRecord, month: NaiveDate) -> MonthState {
    MonthState::of(
        record
            .month_closes
            .iter()
            .filter(|close| close.month == month)
            .map(|close| close.reopen.is_some()),
    )
}

fn live_account_closes(record: &MonthsRecord, month: NaiveDate) -> BTreeSet<Uuid> {
    record
        .account_closes
        .iter()
        .filter(|close| close.month == month && close.reopen.is_none())
        .map(|close| close.account_id)
        .collect()
}

pub struct ListMonthsRequest {
    pub year: i32,
}

#[derive(Debug)]
pub struct ListMonthsResponse {
    pub data: Vec<MonthSummary>,
}

pub struct ListMonthsUseCase {
    months: Arc<dyn MonthCloseRepository>,
}

impl ListMonthsUseCase {
    pub fn new(months: Arc<dyn MonthCloseRepository>) -> Self {
        Self { months }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListMonthsRequest,
    ) -> Result<ListMonthsResponse, UseCaseError> {
        actor.require(ACCOUNT_READ)?;
        let (Some(start), Some(end)) = (
            NaiveDate::from_ymd_opt(request.year, 1, 1)
                .filter(|_| (FIRST_YEAR..=LAST_YEAR).contains(&request.year)),
            NaiveDate::from_ymd_opt(request.year, 12, 1),
        ) else {
            return Err(invalid(
                "year",
                &format!("Informe um ano entre {FIRST_YEAR} e {LAST_YEAR}."),
            ));
        };
        let record = self.months.record(actor.company_id(), start).await?;
        let oldest_closed = record
            .month_closes
            .iter()
            .filter(|close| close.reopen.is_none())
            .map(|close| close.month)
            .min();
        let oldest_account =
            oldest_closable_month(record.accounts.iter().map(|account| &account.timeline));
        let Some(oldest) = oldest_account.into_iter().chain(oldest_closed).min() else {
            return Ok(ListMonthsResponse { data: Vec::new() });
        };
        let newest = end.min(first_day(today()));
        let oldest = oldest.max(start);
        let mut data = Vec::new();
        let mut month = newest;
        while month >= oldest {
            let closed = live_account_closes(&record, month);
            let required: Vec<Uuid> = record
                .accounts
                .iter()
                .filter(|account| account.timeline.required_for(month))
                .map(|account| account.id)
                .collect();
            data.push(MonthSummary {
                month,
                state: month_state(&record, month),
                changed_after_close: record.live_marks().any(|mark| mark.month == month),
                required_accounts: required.len(),
                closed_accounts: required.iter().filter(|id| closed.contains(id)).count(),
            });
            let Some(previous) = month.checked_sub_months(Months::new(1)) else {
                break;
            };
            month = previous;
        }
        Ok(ListMonthsResponse { data })
    }
}

pub struct MonthReader {
    reader: Arc<ReconciliationReader>,
    months: Arc<dyn MonthCloseRepository>,
}

impl MonthReader {
    pub fn new(reader: Arc<ReconciliationReader>, months: Arc<dyn MonthCloseRepository>) -> Self {
        Self { reader, months }
    }

    pub async fn detail(
        &self,
        actor: &Actor,
        month: NaiveDate,
    ) -> Result<MonthDetail, UseCaseError> {
        let month = first_day(month);
        let company_id = actor.company_id();
        let previous = month.checked_sub_months(Months::new(1)).unwrap_or(month);
        let record = self.months.record(company_id, previous).await?;
        let mut listed: Vec<&MonthAccount> = record
            .accounts
            .iter()
            .filter(|account| account.timeline.exists_in(month))
            .collect();
        listed.sort_by_key(|account| (account.name.to_lowercase(), account.id));
        let live_close = |account_id: Uuid, of: NaiveDate| {
            record.account_closes.iter().any(|close| {
                close.account_id == account_id && close.month == of && close.reopen.is_none()
            })
        };
        let inputs: Vec<MonthAccountInput> = listed
            .iter()
            .map(|account| MonthAccountInput {
                id: account.id,
                mode: account.mode,
                first_close_month: account.timeline.first_close_month,
                live_close: live_close(account.id, month),
                previous_closed: previous < month && live_close(account.id, previous),
                next_to_close: account
                    .last_closed_month
                    .and_then(|last| last.checked_add_months(Months::new(1))),
            })
            .collect();
        let reads = self
            .reader
            .month_accounts(company_id, month, &inputs)
            .await?;
        let this_month: Vec<_> = record
            .account_closes
            .iter()
            .filter(|close| close.month == month)
            .collect();
        let month_closes: Vec<_> = record
            .month_closes
            .iter()
            .filter(|close| close.month == month)
            .collect();
        let live_month = month_closes.iter().find(|close| close.reopen.is_none());

        let users: Vec<Uuid> = reads
            .iter()
            .filter_map(|read| {
                read.statement
                    .as_ref()
                    .map(|statement| statement.uploaded_by())
            })
            .chain(this_month.iter().flat_map(|close| {
                std::iter::once(close.closed_by).chain(close.reopen.iter().map(|reopen| reopen.by))
            }))
            .chain(month_closes.iter().flat_map(|close| {
                std::iter::once(close.closed_by).chain(close.reopen.iter().map(|reopen| reopen.by))
            }))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let names = if users.is_empty() {
            HashMap::new()
        } else {
            self.reader.members().names(company_id, &users).await?
        };
        let name = |id: Uuid| names.get(&id).cloned();
        let owner_count = self.reader.owners().owner_count(company_id).await?.max(1);

        let accounts = listed
            .iter()
            .zip(reads)
            .map(|(account, read)| {
                let closes: Vec<_> = this_month
                    .iter()
                    .filter(|close| close.account_id == account.id)
                    .collect();
                let live = closes.iter().find(|close| close.reopen.is_none());
                let reopened = live.is_none() && !closes.is_empty();
                let state = match (&read.facts, live) {
                    (Some(facts), _) => facts.state(reopened),
                    (None, Some(_)) => AccountState::Closed,
                    (None, None) if reopened => AccountState::Reopened,
                    (None, None) => AccountState::Open,
                };
                let reopen_preview = live.map(|_| {
                    let account_months: Vec<NaiveDate> = record
                        .account_closes
                        .iter()
                        .filter(|close| {
                            close.account_id == account.id
                                && close.month >= month
                                && close.reopen.is_none()
                        })
                        .map(|close| close.month)
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    let company_months = record
                        .month_closes
                        .iter()
                        .filter(|close| {
                            close.reopen.is_none() && account_months.contains(&close.month)
                        })
                        .map(|close| close.month)
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    ReopenPreview {
                        account_months,
                        company_months,
                    }
                });
                MonthAccountView {
                    account: (*account).clone(),
                    required: account.timeline.required_for(month),
                    state,
                    statement: read.statement.as_ref().map(|statement| MonthStatementView {
                        uploaded_at: statement.uploaded_at(),
                        uploaded_by_name: name(statement.uploaded_by()),
                    }),
                    difference: read.facts.as_ref().and(read.balances.difference),
                    balances: read.balances,
                    close: live.map(|close| MonthLiveClose {
                        id: close.id,
                        closed_at: close.closed_at,
                        closed_by_name: name(close.closed_by),
                    }),
                    can_close: read.facts.as_ref().map(|facts| facts.check()),
                    reopen_preview,
                }
            })
            .collect();

        let account_names: HashMap<Uuid, &str> = record
            .accounts
            .iter()
            .map(|account| (account.id, account.name.as_str()))
            .collect();
        let reasons = sees_reasons(actor);
        let mut history: Vec<HistoryEntry> = Vec::new();
        for close in &this_month {
            let Some(account_name) = account_names
                .get(&close.account_id)
                .map(|name| Some(name.to_string()))
            else {
                continue;
            };
            history.push(HistoryEntry {
                kind: HistoryKind::AccountClosed,
                at: close.closed_at,
                by_name: name(close.closed_by),
                account_name: account_name.clone(),
                reason: None,
                invoice_number: None,
            });
            if let Some(reopen) = &close.reopen {
                history.push(HistoryEntry {
                    kind: HistoryKind::AccountReopened,
                    at: reopen.at,
                    by_name: name(reopen.by),
                    account_name,
                    reason: reasons.then(|| reopen.reason.clone()),
                    invoice_number: None,
                });
            }
        }
        for close in &month_closes {
            history.push(HistoryEntry {
                kind: HistoryKind::MonthClosed,
                at: close.closed_at,
                by_name: name(close.closed_by),
                account_name: None,
                reason: None,
                invoice_number: None,
            });
            if let Some(reopen) = &close.reopen {
                history.push(HistoryEntry {
                    kind: HistoryKind::MonthReopened,
                    at: reopen.at,
                    by_name: name(reopen.by),
                    account_name: None,
                    reason: reasons.then(|| reopen.reason.clone()),
                    invoice_number: None,
                });
            }
        }
        for mark in record.marks.iter().filter(|mark| mark.month == month) {
            history.push(HistoryEntry {
                kind: HistoryKind::ChangedAfterClose,
                at: mark.occurred_at,
                by_name: None,
                account_name: None,
                reason: None,
                invoice_number: mark.invoice_number,
            });
        }
        history.sort_by(|a, b| b.at.cmp(&a.at).then(a.kind.order().cmp(&b.kind.order())));

        let marks: Vec<MonthMarkEntry> = record
            .live_marks()
            .filter(|mark| mark.month == month)
            .cloned()
            .collect();
        Ok(MonthDetail {
            month,
            state: month_state(&record, month),
            changed_after_close: !marks.is_empty(),
            marks,
            closed_at: live_month.map(|close| close.closed_at),
            closed_by_name: live_month.and_then(|close| name(close.closed_by)),
            stock_locked: STOCK_LOCK_ACTIVE,
            accounts,
            history,
            owner_count,
        })
    }
}

impl HistoryKind {
    fn order(&self) -> u8 {
        match self {
            HistoryKind::MonthReopened => 0,
            HistoryKind::MonthClosed => 1,
            HistoryKind::AccountReopened => 2,
            HistoryKind::AccountClosed => 3,
            HistoryKind::ChangedAfterClose => 4,
        }
    }
}

pub struct GetMonthRequest {
    pub month: NaiveDate,
}

#[derive(Debug)]
pub struct GetMonthResponse {
    pub data: MonthDetail,
}

pub struct GetMonthUseCase {
    months: MonthReader,
}

impl GetMonthUseCase {
    pub fn new(reader: Arc<ReconciliationReader>, months: Arc<dyn MonthCloseRepository>) -> Self {
        Self {
            months: MonthReader::new(reader, months),
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetMonthRequest,
    ) -> Result<GetMonthResponse, UseCaseError> {
        actor.require(ACCOUNT_READ)?;
        let month = checked_month(request.month)?;
        if month > first_day(today()) {
            return Err(UseCaseError::NotFound("month"));
        }
        Ok(GetMonthResponse {
            data: self.months.detail(actor, month).await?,
        })
    }
}

#[cfg(test)]
mod tests;
