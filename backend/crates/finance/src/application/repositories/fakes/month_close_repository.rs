use std::collections::BTreeSet;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use uuid::Uuid;

use super::bank_statement_repository::{FakeBankStatementRepository, FakeStatementState};
use crate::application::repositories::traits::month_close_repository::{
    AccountCloseEntry, MonthAccount, MonthCloseEntry, MonthCloseRepository, MonthsRecord,
    ReopenEntry,
};
use crate::enterprise::entities::bank_statement::first_day;
use crate::enterprise::statement::month_close::AccountTimeline;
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
}
