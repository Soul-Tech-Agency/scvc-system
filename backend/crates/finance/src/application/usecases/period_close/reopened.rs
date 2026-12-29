use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::require_owner_user;
use crate::application::repositories::traits::month_close_repository::{
    MonthCloseRepository, ReopenEntry,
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

type Key = (Option<Uuid>, NaiveDate);

type Events<'a> =
    BTreeMap<(Reverse<DateTime<Utc>>, Option<Uuid>), (&'a ReopenEntry, Vec<NaiveDate>)>;

fn not_closed_again<'a>(
    closes: impl Iterator<Item = (Key, Option<&'a ReopenEntry>)>,
) -> BTreeMap<Key, &'a ReopenEntry> {
    let mut latest: BTreeMap<Key, &ReopenEntry> = BTreeMap::new();
    let mut live: BTreeSet<Key> = BTreeSet::new();
    for (key, reopen) in closes {
        match reopen {
            None => {
                live.insert(key);
            }
            Some(reopen) => {
                let found = latest.entry(key).or_insert(reopen);
                if reopen.at > found.at {
                    *found = reopen;
                }
            }
        }
    }
    latest.retain(|key, _| !live.contains(key));
    latest
}

impl ListReopenedUseCase {
    pub fn new(reader: Arc<ReconciliationReader>, months: Arc<dyn MonthCloseRepository>) -> Self {
        Self { reader, months }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<ListReopenedResponse, UseCaseError> {
        let user_id = require_owner_user(actor)?;
        let company_id = actor.company_id();
        let record = self.months.record(company_id, NaiveDate::default()).await?;
        let names_of_accounts: HashMap<Uuid, &str> = record
            .accounts
            .iter()
            .filter(|account| !account.removed)
            .map(|account| (account.id, account.name.as_str()))
            .collect();
        let accounts = not_closed_again(
            record
                .account_closes
                .iter()
                .filter(|close| names_of_accounts.contains_key(&close.account_id))
                .map(|close| ((Some(close.account_id), close.month), close.reopen.as_ref())),
        );
        let mut months = not_closed_again(
            record
                .month_closes
                .iter()
                .map(|close| ((None, close.month), close.reopen.as_ref())),
        );
        months.retain(|(_, month), reopen| {
            !accounts
                .iter()
                .any(|((_, of), found)| of == month && found.at == reopen.at)
        });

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
