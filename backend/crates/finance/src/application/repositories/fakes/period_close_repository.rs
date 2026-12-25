use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use uuid::Uuid;

use super::bank_statement_repository::{
    FakeBankStatementRepository, FakeMonthClose, FakeReopen, FakeStatementState,
};
use crate::application::repositories::traits::bank_statement_repository::CloseRecord;
use crate::application::repositories::traits::period_close_repository::{
    AccountReopen, CloseSettings, CloseSettingsChange, CloseSnapshot, CloseWrite, MonthCloseIntent,
    NewAccountClose, PeriodCloseRef, PeriodCloseRepository, ReopenSet, ReopenWrite, SettingsWrite,
    StatementStamp,
};
use crate::enterprise::entities::bank_statement::last_day;
use crate::enterprise::statement::month_close::MonthCloseCause;

fn conflict(table: &str) -> RepositoryError {
    RepositoryError::Conflict(format!("finance.{table}"))
}

impl FakeStatementState {
    fn interleave(&mut self) {
        if let Some(change) = self.before_write.take() {
            change(self);
        }
    }

    fn live_closes(&self, account_id: Uuid) -> impl Iterator<Item = &CloseRecord> {
        self.closes
            .iter()
            .filter(move |(account, close)| *account == account_id && !close.reopened)
            .map(|(_, close)| close)
    }

    fn snapshot(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
    ) -> Option<CloseSnapshot> {
        let found = self.accounts.iter().find(|candidate| {
            candidate.account.company_id() == company_id && candidate.account.id() == account_id
        })?;
        let previous = month.checked_sub_months(chrono::Months::new(1));
        let statement = self
            .statements
            .iter()
            .map(|(statement, _)| statement)
            .find(|statement| {
                statement.company_id() == company_id
                    && statement.account_id() == account_id
                    && statement.month() == month
            });
        let range = month..=last_day(month);
        let mine = |company: Uuid, account: Uuid| company == company_id && account == account_id;
        Some(
            CloseSnapshot {
                statement_mode: found.mode,
                first_close_month: self
                    .first_months
                    .iter()
                    .find(|(account, _)| *account == account_id)
                    .map(|(_, first)| *first),
                previous_closed: self
                    .live_closes(account_id)
                    .any(|close| Some(close.month) == previous),
                statement: statement.map(|statement| StatementStamp {
                    id: statement.id(),
                    version: statement.version(),
                    sha256: *statement.sha256(),
                }),
                entries: self
                    .entries
                    .iter()
                    .filter(|stored| {
                        mine(stored.company_id, stored.account_id)
                            && range.contains(&stored.entry.occurred_on)
                    })
                    .map(|stored| {
                        (
                            stored.entry.id,
                            stored.entry.occurred_on,
                            stored.entry.amount,
                        )
                    })
                    .collect(),
                manual_matches: statement
                    .map(|statement| {
                        self.matches
                            .iter()
                            .filter(|found| found.statement_id == statement.id())
                            .map(|found| found.id)
                            .collect()
                    })
                    .unwrap_or_default(),
                exclusions: statement
                    .map(|statement| {
                        self.exclusions
                            .iter()
                            .filter(|(id, _)| *id == statement.id())
                            .map(|(_, exclusion)| *exclusion)
                            .collect()
                    })
                    .unwrap_or_default(),
                system_balance: found.account.opening_balance()
                    + self
                        .entries
                        .iter()
                        .filter(|stored| {
                            mine(stored.company_id, stored.account_id)
                                && stored.entry.occurred_on <= last_day(month)
                        })
                        .map(|stored| stored.entry.amount)
                        .sum::<i64>(),
            }
            .sorted(),
        )
    }

    fn reopen_set(&self, account_id: Uuid, company_id: Uuid, month: NaiveDate) -> ReopenSet {
        let mut account: Vec<PeriodCloseRef> = self
            .live_closes(account_id)
            .filter(|close| close.month >= month)
            .map(|close| PeriodCloseRef {
                id: close.id,
                month: close.month,
            })
            .collect();
        account.sort_by_key(|close| close.month);
        let mut company: Vec<PeriodCloseRef> = self
            .month_closes
            .iter()
            .filter(|close| {
                close.company_id == company_id
                    && !close.reopened
                    && account.iter().any(|found| found.month == close.month)
            })
            .map(|close| PeriodCloseRef {
                id: close.id,
                month: close.month,
            })
            .collect();
        company.sort_by_key(|close| close.month);
        ReopenSet { account, company }
    }
}

#[async_trait]
impl PeriodCloseRepository for FakeBankStatementRepository {
    async fn bill_figure(
        &self,
        _company_id: Uuid,
        _account_id: Uuid,
        _month: NaiveDate,
    ) -> Result<Option<i64>, RepositoryError> {
        Ok(None)
    }

    async fn close_settings(
        &self,
        company_id: Uuid,
        account_id: Uuid,
    ) -> Result<CloseSettings, RepositoryError> {
        Ok(self.with(|state| {
            let version = state
                .settings_versions
                .iter()
                .find(|(account, _)| *account == account_id)
                .map(|(_, version)| *version)
                .unwrap_or_default();
            let owned = state.accounts.iter().any(|found| {
                found.account.id() == account_id && found.account.company_id() == company_id
            });
            if !owned {
                return CloseSettings::default();
            }
            CloseSettings {
                statement_mode: (version > 0)
                    .then(|| {
                        state
                            .accounts
                            .iter()
                            .find(|found| found.account.id() == account_id)
                            .map(|found| found.mode)
                    })
                    .flatten(),
                first_close_month: state
                    .first_months
                    .iter()
                    .find(|(account, _)| *account == account_id)
                    .map(|(_, first)| *first),
                version,
                last_closed_month: state.live_closes(account_id).map(|close| close.month).max(),
            }
        }))
    }

    async fn save_close_settings(
        &self,
        change: &CloseSettingsChange,
        action: &ActionPerformed,
    ) -> Result<SettingsWrite, RepositoryError> {
        self.with(|state| {
            state.interleave();
            let Some(at) = state.accounts.iter().position(|found| {
                found.account.id() == change.account_id
                    && found.account.company_id() == change.company_id
                    && !found.account.is_removed()
            }) else {
                return Err(conflict("accounts"));
            };
            if state.live_closes(change.account_id).next().is_some() {
                return Ok(SettingsWrite::Closed);
            }
            if change.leaves_statement
                && let Some(month) = state
                    .statements
                    .iter()
                    .filter(|(statement, _)| statement.account_id() == change.account_id)
                    .map(|(statement, _)| statement.month())
                    .max()
            {
                return Ok(SettingsWrite::Statement(month));
            }
            let version = state
                .settings_versions
                .iter()
                .find(|(account, _)| *account == change.account_id)
                .map(|(_, version)| *version)
                .unwrap_or_default();
            if version != change.version {
                return Err(conflict("account_close_settings"));
            }
            state
                .settings_versions
                .retain(|(account, _)| *account != change.account_id);
            state
                .settings_versions
                .push((change.account_id, version + 1));
            state
                .first_months
                .retain(|(account, _)| *account != change.account_id);
            if let Some(first) = change.first_close_month {
                state.first_months.push((change.account_id, first));
            }
            state.accounts[at].mode = change.statement_mode;
            state.actions.push(action.clone());
            state.writes += 1;
            Ok(SettingsWrite::Saved)
        })
    }

    async fn close_period(
        &self,
        close: &NewAccountClose,
        expected: &CloseSnapshot,
        month: &MonthCloseIntent,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<CloseWrite, RepositoryError> {
        self.with(|state| {
            state.interleave();
            if state
                .live_closes(close.account_id)
                .any(|found| found.month == close.month)
            {
                return Ok(CloseWrite::AlreadyClosed);
            }
            let current = state
                .snapshot(close.company_id, close.account_id, close.month)
                .ok_or_else(|| conflict("accounts"))?;
            if &current != expected {
                return Err(conflict("account_period_closes"));
            }
            state.closes.push((
                close.account_id,
                CloseRecord {
                    id: close.id,
                    month: close.month,
                    closed_by: close.closed_by,
                    closed_at: close.closed_at,
                    system_balance: close.system_balance,
                    compared_balance: close.compared_balance,
                    compared_source: close.compared_source.as_str().to_string(),
                    reopened: false,
                },
            ));
            state.actions.push(action.clone());
            state.events.extend_from_slice(events);
            state.writes += 1;
            if !state
                .month_open_accounts(close.company_id, close.month)
                .is_empty()
                || state
                    .live_month_close(close.company_id, close.month)
                    .is_some()
            {
                return Ok(CloseWrite::Closed);
            }
            state.month_closes.push(FakeMonthClose {
                id: month.id,
                company_id: close.company_id,
                month: close.month,
                reopened: false,
                closed_by: close.closed_by,
                closed_at: close.closed_at,
                cause: MonthCloseCause::LastAccount,
            });
            state.actions.push(month.action.clone());
            state.events.extend_from_slice(&month.events);
            Ok(CloseWrite::ClosedWithMonth)
        })
    }

    async fn reopen_set(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
    ) -> Result<ReopenSet, RepositoryError> {
        Ok(self.with(|state| state.reopen_set(account_id, company_id, month)))
    }

    async fn reopen_period(
        &self,
        reopen: &AccountReopen,
        expected: &ReopenSet,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<ReopenWrite, RepositoryError> {
        self.with(|state| {
            state.interleave();
            let current = state.reopen_set(reopen.account_id, reopen.company_id, reopen.month);
            if !current.closes(reopen.month) {
                return Ok(ReopenWrite::NotClosed);
            }
            if &current != expected {
                return Err(conflict("account_period_closes"));
            }
            for (account, close) in &mut state.closes {
                if *account == reopen.account_id
                    && current.account.iter().any(|found| found.id == close.id)
                {
                    close.reopened = true;
                }
            }
            for close in &current.account {
                state.reopens.push(FakeReopen {
                    close_id: close.id,
                    cause: if close.month == reopen.month {
                        "account"
                    } else {
                        "earlier_account"
                    },
                    reason: reopen.reason.as_str().to_string(),
                    by: reopen.reopened_by,
                    at: reopen.reopened_at,
                });
            }
            for close in &mut state.month_closes {
                if current.company.iter().any(|found| found.id == close.id) {
                    close.reopened = true;
                    state.reopens.push(FakeReopen {
                        close_id: close.id,
                        cause: "account_reopen",
                        reason: reopen.reason.as_str().to_string(),
                        by: reopen.reopened_by,
                        at: reopen.reopened_at,
                    });
                }
            }
            state.actions.push(action.clone());
            state.events.extend_from_slice(events);
            state.writes += 1;
            Ok(ReopenWrite::Reopened)
        })
    }
}
