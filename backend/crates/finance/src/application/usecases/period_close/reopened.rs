use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::require_owner_user;
use crate::application::repositories::traits::month_close_repository::{
    MonthCloseRepository, MonthMarkEntry, ReopenEntry,
};
use crate::application::usecases::bank_statement::reconciliation::ReconciliationReader;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReopenedPeriod {
    pub account_name: Option<String>,
    pub months: Vec<NaiveDate>,
    pub reopened_at: DateTime<Utc>,
    pub reopened_by_name: Option<String>,
    pub reason: String,
}

#[derive(Debug)]
pub struct ListReopenedResponse {
    pub data: Vec<ReopenedPeriod>,
}

pub struct ListReopenedUseCase {
    reader: Arc<ReconciliationReader>,
    months: Arc<dyn MonthCloseRepository>,
}

const SHOWN_AFTER_CLOSED_AGAIN_DAYS: i64 = 7;

type Events<'a> =
    BTreeMap<(Reverse<DateTime<Utc>>, Option<Uuid>), (&'a ReopenEntry, Vec<NaiveDate>)>;

type Key = (Option<Uuid>, NaiveDate);

struct Close<'a> {
    key: Key,
    closed_at: DateTime<Utc>,
    reopen: Option<&'a ReopenEntry>,
}

/// Every reopening not closed again, and those closed again less than a week before `now`.
fn still_shown<'a>(closes: &[Close<'a>], now: DateTime<Utc>) -> Vec<(Key, &'a ReopenEntry)> {
    closes
        .iter()
        .filter_map(|close| Some((close.key, close.reopen?)))
        .filter(|(key, reopen)| {
            closes
                .iter()
                .filter(|other| other.key == *key && other.closed_at >= reopen.at)
                .map(|other| other.closed_at)
                .min()
                .is_none_or(|again| now - again < TimeDelta::days(SHOWN_AFTER_CLOSED_AGAIN_DAYS))
        })
        .collect()
}

impl ListReopenedUseCase {
    pub fn new(reader: Arc<ReconciliationReader>, months: Arc<dyn MonthCloseRepository>) -> Self {
        Self { reader, months }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<ListReopenedResponse, UseCaseError> {
        let user_id = require_owner_user(actor)?;
        let company_id = actor.company_id();
        let record = self.months.record(company_id, NaiveDate::default()).await?;
        let now = shared_kernel::now();
        let names_of_accounts: HashMap<Uuid, &str> = record
            .accounts
            .iter()
            .map(|account| (account.id, account.name.as_str()))
            .collect();
        let account_closes: Vec<Close> = record
            .account_closes
            .iter()
            .map(|close| Close {
                key: (Some(close.account_id), close.month),
                closed_at: close.closed_at,
                reopen: close.reopen.as_ref(),
            })
            .collect();
        let month_closes: Vec<Close> = record
            .month_closes
            .iter()
            .map(|close| Close {
                key: (None, close.month),
                closed_at: close.closed_at,
                reopen: close.reopen.as_ref(),
            })
            .collect();
        let listed: BTreeSet<Uuid> = record
            .accounts
            .iter()
            .filter(|account| !account.removed)
            .map(|account| account.id)
            .collect();
        let mut accounts = still_shown(&account_closes, now);
        accounts.retain(|((id, _), reopen)| {
            id.is_some_and(|id| listed.contains(&id))
                || now - reopen.at < TimeDelta::days(SHOWN_AFTER_CLOSED_AGAIN_DAYS)
        });
        let mut months = still_shown(&month_closes, now);
        months.retain(|((_, month), reopen)| {
            !record.account_closes.iter().any(|close| {
                close.month == *month
                    && close
                        .reopen
                        .as_ref()
                        .is_some_and(|found| found.at == reopen.at)
            })
        });
        accounts.sort_by_key(|((_, month), _)| *month);
        months.sort_by_key(|((_, month), _)| *month);

        let mut events: Events = BTreeMap::new();
        for ((account_id, month), reopen) in accounts.into_iter().chain(months) {
            if reopen.by != user_id {
                events
                    .entry((Reverse(reopen.at), account_id))
                    .or_insert((reopen, Vec::new()))
                    .1
                    .push(month);
            }
        }
        if events.is_empty() {
            return Ok(ListReopenedResponse { data: Vec::new() });
        }

        let users: Vec<Uuid> = events
            .values()
            .map(|(reopen, _)| reopen.by)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let names = self.reader.members().names(company_id, &users).await?;
        let data = events
            .into_iter()
            .map(|((_, account_id), (reopen, months))| ReopenedPeriod {
                account_name: account_id
                    .and_then(|id| names_of_accounts.get(&id))
                    .map(|name| name.to_string()),
                months,
                reopened_at: reopen.at,
                reopened_by_name: names.get(&reopen.by).cloned(),
                reason: reopen.reason.clone(),
            })
            .collect();
        Ok(ListReopenedResponse { data })
    }
}

/// Notes canceled at SEFAZ in the last 7 days, in months still closed, newest first.
pub struct ListChangedUseCase {
    months: Arc<dyn MonthCloseRepository>,
}

impl ListChangedUseCase {
    pub fn new(months: Arc<dyn MonthCloseRepository>) -> Self {
        Self { months }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<Vec<MonthMarkEntry>, UseCaseError> {
        require_owner_user(actor)?;
        let record = self
            .months
            .record(actor.company_id(), NaiveDate::default())
            .await?;
        let since = shared_kernel::now() - TimeDelta::days(SHOWN_AFTER_CLOSED_AGAIN_DAYS);
        let mut marks: Vec<MonthMarkEntry> = record
            .live_marks()
            .filter(|mark| mark.occurred_at > since)
            .cloned()
            .collect();
        marks.sort_by_key(|mark| Reverse(mark.occurred_at));
        Ok(marks)
    }
}
