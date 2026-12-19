use std::collections::BTreeMap;

use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::repositories::traits::unit_of_work::{Changes, Stored, closed_period_of};
use crate::application::usecases::{Repositories, rule};
use crate::enterprise::value_objects::calendar::format_month;
use crate::enterprise::value_objects::period_touch::{ClosedPeriod, PeriodTouch, under_horizon};

pub const PERIOD_CLOSED: &str = "period_closed";
pub const INTERCOMPANY_PERIOD_CLOSED: &str = "O período está fechado em uma das companhias.";

pub fn account_closed(account_name: &str, month: NaiveDate) -> UseCaseError {
    rule(
        PERIOD_CLOSED,
        &format!(
            "A conta {account_name} está fechada em {}. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta.",
            format_month(month)
        ),
    )
}

pub fn intercompany_closed() -> UseCaseError {
    rule(PERIOD_CLOSED, INTERCOMPANY_PERIOD_CLOSED)
}

/// ADR 0045 D3 layer 1: the first touched (account, month) under its account's closed horizon,
/// read without a lock. The unit of work checks again under the period keys.
pub async fn first_closed(
    repositories: &Repositories,
    changes: &Changes,
) -> Result<Option<(Uuid, ClosedPeriod)>, UseCaseError> {
    let mut touches: Vec<PeriodTouch> = changes
        .periods
        .iter()
        .filter(|touch| touch.account_id.is_some())
        .copied()
        .collect();
    for change in &changes.transactions {
        let transaction = change.entity();
        touches.push(PeriodTouch::account(
            transaction.company_id(),
            transaction.account_id(),
            transaction.occurred_on(),
        ));
        if let Stored::Changed(_) = change
            && let Some(stored) = repositories
                .transactions
                .find(transaction.company_id(), transaction.id())
                .await?
        {
            touches.push(PeriodTouch::account(
                stored.company_id(),
                stored.account_id(),
                stored.occurred_on(),
            ));
        }
    }
    let mut by_company: BTreeMap<Uuid, Vec<Uuid>> = BTreeMap::new();
    for touch in &touches {
        if let Some(account_id) = touch.account_id {
            by_company
                .entry(touch.company_id)
                .or_default()
                .push(account_id);
        }
    }
    let mut locked: Vec<(NaiveDate, Uuid, Uuid)> = Vec::new();
    for (company_id, mut accounts) in by_company {
        accounts.sort();
        accounts.dedup();
        let closed = repositories
            .accounts
            .closed_through(company_id, &accounts)
            .await?;
        locked.extend(touches.iter().filter_map(|touch| {
            let account_id = touch.account_id?;
            let last = closed.get(&account_id)?;
            (touch.company_id == company_id && under_horizon(*last, touch.month)).then_some((
                touch.month,
                account_id,
                company_id,
            ))
        }));
    }
    locked.sort();
    Ok(locked.first().map(|(month, account_id, company_id)| {
        (
            *company_id,
            ClosedPeriod {
                account_id: *account_id,
                month: *month,
            },
        )
    }))
}

pub async fn refusal(
    repositories: &Repositories,
    company_id: Uuid,
    closed: ClosedPeriod,
) -> Result<UseCaseError, UseCaseError> {
    let name = repositories
        .accounts
        .find_any(company_id, closed.account_id)
        .await?
        .map(|account| account.name().to_string())
        .unwrap_or_default();
    Ok(account_closed(&name, closed.month))
}

/// Commits a write that may touch an account's transactions: refused with 422 `period_closed`
/// when a touched (account, date) is under the account's closed horizon, before the commit or by
/// the unit of work under the period keys.
pub async fn commit(repositories: &Repositories, changes: Changes) -> Result<bool, UseCaseError> {
    if let Some((company_id, closed)) = first_closed(repositories, &changes).await? {
        return Err(refusal(repositories, company_id, closed).await?);
    }
    let company_ids: Vec<Uuid> = changes
        .transactions
        .iter()
        .map(|change| change.entity().company_id())
        .chain(changes.periods.iter().map(|touch| touch.company_id))
        .chain(
            changes
                .accounts
                .iter()
                .map(|change| change.entity().company_id()),
        )
        .collect();
    match repositories.unit_of_work.commit(changes).await {
        Ok(written) => Ok(written),
        Err(error) => match closed_period_of(&error) {
            Some(closed) => {
                for company_id in company_ids {
                    if repositories
                        .accounts
                        .find_any(company_id, closed.account_id)
                        .await?
                        .is_some()
                    {
                        return Err(refusal(repositories, company_id, closed).await?);
                    }
                }
                Err(account_closed("", closed.month))
            }
            None => Err(error.into()),
        },
    }
}
