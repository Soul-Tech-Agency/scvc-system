use std::collections::BTreeSet;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use uuid::Uuid;

use super::bank_statement_repository::{
    FakeBankStatementRepository, FakeMonthClose, FakeReopen, FakeStatementState,
};
use crate::application::repositories::traits::month_close_repository::{
    AccountCloseEntry, MonthAccount, MonthCloseEntry, MonthCloseRepository, MonthCloseWrite,
    MonthReopen, MonthReopenWrite, MonthsRecord, NewMonthClose, ReopenEntry,
};
use crate::enterprise::entities::bank_statement::{first_day, last_day};
use crate::enterprise::statement::month_close::{AccountTimeline, MonthCloseCause, open_required};
use crate::enterprise::value_objects::calendar::date_of;

impl FakeStatementState {
    fn reopen_of(&self, close_id: Uuid, closed_at: DateTime<Utc>) -> ReopenEntry {
        self.reopens
            .iter()
            .find(|reopen| reopen.close_id == close_id)
            .map(|reopen| ReopenEntry {
                by: reopen.by,
                at: reopen.at,
                reason: reopen.reason.clone(),
            })
            .unwrap_or(ReopenEntry {
                by: Uuid::nil(),
                at: closed_at,
                reason: String::new(),
            })
    }

    pub fn live_month_close(&self, company_id: Uuid, month: NaiveDate) -> Option<Uuid> {
        self.month_closes
            .iter()
            .find(|close| close.company_id == company_id && close.month == month && !close.reopened)
            .map(|close| close.id)
    }

    pub fn month_open_accounts(&self, company_id: Uuid, month: NaiveDate) -> Vec<(Uuid, String)> {
        let record = self.months_record(company_id, month, last_day(month));
        let closed: BTreeSet<Uuid> = record
            .account_closes
            .iter()
            .filter(|close| close.month == month && close.reopen.is_none())
            .map(|close| close.account_id)
            .collect();
        let open: BTreeSet<Uuid> = open_required(
            record
                .accounts
                .iter()
                .map(|account| (account.id, &account.timeline)),
            month,
            &closed,
        )
        .into_iter()
        .collect();
        let mut named: Vec<(Uuid, String)> = record
            .accounts
            .into_iter()
            .filter(|account| open.contains(&account.id))
            .map(|account| (account.id, account.name))
            .collect();
        named.sort_by_key(|(id, name)| (name.to_lowercase(), *id));
        named
    }

    pub fn months_record(&self, company_id: Uuid, from: NaiveDate, to: NaiveDate) -> MonthsRecord {
        let accounts: Vec<MonthAccount> = self
            .accounts
            .iter()
            .filter(|found| found.account.company_id() == company_id)
            .map(|found| {
                let id = found.account.id();
                MonthAccount {
                    id,
                    name: found.account.name().to_string(),
                    kind: found.account.kind(),
                    mode: found.mode,
                    removed: found.account.is_removed(),
                    timeline: AccountTimeline {
                        opening_on: found.account.opening_on(),
                        removed_on: found.account.deleted_at().map(date_of),
                        first_close_month: self
                            .first_months
                            .iter()
                            .find(|(account, _)| *account == id)
                            .map(|(_, first)| *first),
                        moved_months: if found.account.is_removed() {
                            self.entries
                                .iter()
                                .filter(|stored| {
                                    stored.account_id == id
                                        && stored.entry.occurred_on >= from
                                        && stored.entry.occurred_on <= to
                                })
                                .map(|stored| first_day(stored.entry.occurred_on))
                                .collect::<BTreeSet<_>>()
                        } else {
                            BTreeSet::new()
                        },
                    },
                    settings_version: self
                        .settings_versions
                        .iter()
                        .find(|(account, _)| *account == id)
                        .map(|(_, version)| *version)
                        .unwrap_or_default(),
                    last_closed_month: self
                        .closes
                        .iter()
                        .filter(|(account, close)| *account == id && !close.reopened)
                        .map(|(_, close)| close.month)
                        .max(),
                }
            })
            .collect();
        let ids: BTreeSet<Uuid> = accounts.iter().map(|account| account.id).collect();
        let mut account_closes: Vec<AccountCloseEntry> = self
            .closes
            .iter()
            .filter(|(account, close)| ids.contains(account) && close.month >= from)
            .map(|(account, close)| AccountCloseEntry {
                id: close.id,
                account_id: *account,
                month: close.month,
                closed_by: close.closed_by,
                closed_at: close.closed_at,
                reopen: close
                    .reopened
                    .then(|| self.reopen_of(close.id, close.closed_at)),
            })
            .collect();
        account_closes.sort_by_key(|close| (close.month, close.closed_at, close.id));
        let mut month_closes: Vec<MonthCloseEntry> = self
            .month_closes
            .iter()
            .filter(|close| close.company_id == company_id && close.month >= from)
            .map(|close| MonthCloseEntry {
                id: close.id,
                month: close.month,
                closed_by: close.closed_by,
                closed_at: close.closed_at,
                cause: close.cause,
                reopen: close
                    .reopened
                    .then(|| self.reopen_of(close.id, close.closed_at)),
            })
            .collect();
        month_closes.sort_by_key(|close| (close.month, close.closed_at, close.id));
        MonthsRecord {
            accounts,
            account_closes,
            month_closes,
        }
    }
}

#[async_trait]
impl MonthCloseRepository for FakeBankStatementRepository {
    async fn record(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<MonthsRecord, RepositoryError> {
        Ok(self.with(|state| state.months_record(company_id, from, to)))
    }

    async fn close_month(
        &self,
        close: &NewMonthClose,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<MonthCloseWrite, RepositoryError> {
        Ok(self.with(|state| {
            if state
                .live_month_close(close.company_id, close.month)
                .is_some()
            {
                return MonthCloseWrite::AlreadyClosed;
            }
            let open = state.month_open_accounts(close.company_id, close.month);
            if !open.is_empty() {
                return MonthCloseWrite::OpenAccounts(open);
            }
            state.month_closes.push(FakeMonthClose {
                id: close.id,
                company_id: close.company_id,
                month: close.month,
                reopened: false,
                closed_by: close.closed_by,
                closed_at: close.closed_at,
                cause: MonthCloseCause::Manual,
            });
            state.actions.push(action.clone());
            state.events.extend_from_slice(events);
            state.writes += 1;
            MonthCloseWrite::Closed
        }))
    }

    async fn reopen_month(
        &self,
        reopen: &MonthReopen,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<MonthReopenWrite, RepositoryError> {
        self.with(|state| {
            let Some(live) = state.live_month_close(reopen.company_id, reopen.month) else {
                return Ok(MonthReopenWrite::NotClosed);
            };
            if live != reopen.id {
                return Err(RepositoryError::Conflict(
                    "finance.month_closes".to_string(),
                ));
            }
            if let Some(close) = state.month_closes.iter_mut().find(|close| close.id == live) {
                close.reopened = true;
            }
            state.reopens.push(FakeReopen {
                close_id: live,
                cause: "month_reopen",
                reason: reopen.reason.as_str().to_string(),
                by: reopen.reopened_by,
                at: reopen.reopened_at,
            });
            state.actions.push(action.clone());
            state.events.extend_from_slice(events);
            state.writes += 1;
            Ok(MonthReopenWrite::Reopened)
        })
    }
}
