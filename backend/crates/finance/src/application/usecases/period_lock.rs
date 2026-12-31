use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use shared_kernel::{PeriodScope, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::card::check_bills;
use crate::enterprise::entities::title::Title;
use crate::enterprise::entities::transaction::Transaction;
use crate::enterprise::value_objects::calendar::{first_of_month, format_month};
use crate::enterprise::value_objects::period_touch::{ClosedPeriod, PeriodTouch, under_horizon};

fn refused(
    message: String,
    scope: PeriodScope,
    month: NaiveDate,
    account_id: Option<Uuid>,
) -> RepositoryError {
    RepositoryError::PeriodClosed {
        message,
        scope,
        month,
        account_id,
    }
}

/// ADR 0045 R9.7: the one place a refused period becomes the answered refusal. A refusal on an
/// account names it when its name is known; otherwise the sentence stays neutral. The account of a
/// credit card with bills is named as the card (ADR 0053).
pub fn refusal_of(
    closed: ClosedPeriod,
    account_name: Option<&str>,
    has_bills: bool,
) -> RepositoryError {
    match closed {
        ClosedPeriod::Account { account_id, month } => {
            let message = match account_name {
                Some(name) if has_bills => format!(
                    "O cartão {name} está fechado em {}. Para lançar ou corrigir nesse mês, o dono precisa reabrir o cartão.",
                    format_month(month)
                ),
                Some(name) => format!(
                    "A conta {name} está fechada em {}. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta.",
                    format_month(month)
                ),
                None => format!(
                    "A conta está fechada em {}. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta.",
                    format_month(month)
                ),
            };
            refused(message, PeriodScope::Account, month, Some(account_id))
        }
        ClosedPeriod::Month { month } => refused(
            format!(
                "O mês {} está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês.",
                format_month(month)
            ),
            PeriodScope::Month,
            month,
            None,
        ),
    }
}

/// ADR 0045 R9.4: an opening-field change of an account with account closes.
pub fn opening_account_closed(account_id: Uuid, last_closed: NaiveDate) -> UseCaseError {
    refused(
        "Esta conta tem meses fechados. Um dono precisa reabrir a conta para mudar o saldo de abertura.".to_string(),
        PeriodScope::Account,
        last_closed,
        Some(account_id),
    )
    .into()
}

/// ADR 0045 R9.4: a new account, or an opening change, with `opening_on` at or before a closed
/// month of the company; `month` is the latest such month close. No date helps an account whose
/// `stored` opening is already there.
fn opening_month_closed(month: NaiveDate, stored: Option<NaiveDate>) -> UseCaseError {
    let way_out = if stored.is_some_and(|stored| first_of_month(stored) <= month) {
        "Um dono precisa reabrir o mês para mudar o saldo de abertura."
    } else {
        "Escolha uma data de um mês aberto."
    };
    refused(
        format!(
            "O mês {} está fechado no financeiro. {way_out}",
            format_month(month)
        ),
        PeriodScope::Month,
        month,
        None,
    )
    .into()
}

/// ADR 0045 R9.5: a title's category or planting under an intercompany settlement dated in a
/// closed month; `month` is the oldest such month.
pub fn title_month_closed(month: NaiveDate, owner: bool) -> UseCaseError {
    let message = if owner {
        format!(
            "Reabra o mês {} para mudar a categoria ou o talhão.",
            format_month(month)
        )
    } else {
        format!(
            "O mês {} está fechado no financeiro. Um dono precisa reabrir o mês para mudar a categoria ou o talhão.",
            format_month(month)
        )
    };
    refused(message, PeriodScope::Month, month, None).into()
}

/// ADR 0045 R8.4: an intercompany write; `company_name` is the counterparty the flow resolved,
/// `month` the month written.
pub fn intercompany_closed(company_name: &str, month: NaiveDate) -> UseCaseError {
    refused(
        format!(
            "O mês {} está fechado na empresa {company_name}. Lançamentos entre empresas precisam do mês aberto nas duas.",
            format_month(month)
        ),
        PeriodScope::Intercompany,
        month,
        None,
    )
    .into()
}

/// ADR 0045 R9.4: the latest live month close of the company at or after `from`'s month.
pub async fn month_horizon(
    repositories: &Repositories,
    company_id: Uuid,
    from: NaiveDate,
) -> Result<Option<NaiveDate>, UseCaseError> {
    Ok(repositories
        .accounts
        .live_month_closes(company_id, from)
        .await?
        .last()
        .copied())
}

/// ADR 0045 R9.5: which of these months of the company have a live month close, ascending.
pub async fn closed_months(
    repositories: &Repositories,
    company_id: Uuid,
    months: &[NaiveDate],
) -> Result<Vec<NaiveDate>, UseCaseError> {
    let Some(from) = months.iter().min() else {
        return Ok(Vec::new());
    };
    Ok(repositories
        .accounts
        .live_month_closes(company_id, *from)
        .await?
        .into_iter()
        .filter(|month| months.contains(month))
        .collect())
}

/// The months of the due dates of an account's installments without a settlement (user,
/// 2026-12-29): what is paid is held by its payment's date.
pub fn due_months(title: &Title) -> Vec<PeriodTouch> {
    title
        .installments()
        .iter()
        .filter(|installment| installment.settled() == 0)
        .map(|installment| PeriodTouch::month(title.company_id(), installment.due_on()))
        .collect()
}

/// ADR 0045 D3 layer 1: the first touched (account, month) under its account's closed horizon,
/// then the first closed month of the company touched on an account removed now or before,
/// read without a lock. The unit of work checks again under the period keys.
pub async fn first_closed(
    repositories: &Repositories,
    changes: &Changes,
) -> Result<Option<(Uuid, ClosedPeriod)>, UseCaseError> {
    let saved = saved_transactions(repositories, changes).await?;
    first_closed_of(repositories, changes, &saved).await
}

/// The stored copy of each transaction these changes correct or remove.
pub async fn saved_transactions(
    repositories: &Repositories,
    changes: &Changes,
) -> Result<Vec<Transaction>, UseCaseError> {
    let mut saved = Vec::new();
    for change in &changes.transactions {
        if let Stored::Changed(transaction) = change {
            saved.extend(
                repositories
                    .transactions
                    .find(transaction.company_id(), transaction.id())
                    .await?,
            );
        }
    }
    Ok(saved)
}

async fn first_closed_of(
    repositories: &Repositories,
    changes: &Changes,
    saved: &[Transaction],
) -> Result<Option<(Uuid, ClosedPeriod)>, UseCaseError> {
    let mut touches: Vec<PeriodTouch> = changes
        .periods
        .iter()
        .filter(|touch| touch.account_id.is_some())
        .copied()
        .collect();
    touches.extend(
        changes
            .transactions
            .iter()
            .map(Stored::entity)
            .chain(saved)
            .map(|transaction| {
                changes.credit.transaction_touch(
                    transaction.id(),
                    PeriodTouch::account(
                        transaction.company_id(),
                        transaction.account_id(),
                        transaction.occurred_on(),
                    ),
                )
            }),
    );
    let mut by_company: BTreeMap<Uuid, (Vec<Uuid>, Vec<Uuid>)> = BTreeMap::new();
    for touch in &touches {
        let (accounts, cards) = by_company.entry(touch.company_id).or_default();
        accounts.extend(touch.closable_account());
        cards.extend(touch.billed_account());
    }
    let mut locked: Vec<(NaiveDate, Uuid, Uuid)> = Vec::new();
    let mut on_ever_removed: Vec<(NaiveDate, Uuid)> = Vec::new();
    for (company_id, (mut accounts, mut cards)) in by_company {
        accounts.sort();
        accounts.dedup();
        cards.sort();
        cards.dedup();
        let closed = repositories
            .accounts
            .closed_through(company_id, &accounts)
            .await?;
        let bills_closed = if cards.is_empty() {
            HashMap::new()
        } else {
            repositories
                .credit_cards
                .bills_closed_through(company_id, &cards)
                .await?
        };
        locked.extend(touches.iter().filter_map(|touch| {
            let (account_id, last) = match touch.closable_account() {
                Some(account_id) => (account_id, closed.get(&account_id)?),
                None => {
                    let account_id = touch.billed_account()?;
                    (account_id, bills_closed.get(&account_id)?)
                }
            };
            (touch.company_id == company_id && under_horizon(*last, touch.month)).then_some((
                touch.month,
                account_id,
                company_id,
            ))
        }));
        let ever_removed = repositories
            .accounts
            .ever_removed_among(company_id, &accounts)
            .await?;
        let months: Vec<NaiveDate> = touches
            .iter()
            .filter(|touch| {
                touch.company_id == company_id
                    && touch
                        .account_id
                        .is_some_and(|id| ever_removed.contains(&id))
            })
            .map(|touch| touch.month)
            .collect();
        on_ever_removed.extend(
            closed_months(repositories, company_id, &months)
                .await?
                .into_iter()
                .map(|month| (month, company_id)),
        );
    }
    if let Some((month, account_id, company_id)) = locked.into_iter().min() {
        return Ok(Some((
            company_id,
            ClosedPeriod::Account { account_id, month },
        )));
    }
    Ok(on_ever_removed
        .into_iter()
        .min()
        .map(|(month, company_id)| (company_id, ClosedPeriod::Month { month })))
}

/// Refuses to undo a transaction of a removed account until the account is restored. The unit of
/// work checks again with the account locked.
pub async fn check_undone_accounts(
    repositories: &Repositories,
    changes: &Changes,
) -> Result<(), UseCaseError> {
    for transaction in changes.transactions.iter().map(Stored::entity) {
        if transaction.deleted_at().is_some()
            && let Some(account) = repositories
                .accounts
                .find_any(transaction.company_id(), transaction.account_id())
                .await?
        {
            account.check_undo()?;
        }
    }
    Ok(())
}

/// Refuses a write without an account dated in a closed month of the company.
pub async fn check_month(
    repositories: &Repositories,
    company_id: Uuid,
    date: NaiveDate,
) -> Result<(), UseCaseError> {
    match closed_months(repositories, company_id, &[first_of_month(date)])
        .await?
        .first()
    {
        Some(month) => Err(refusal_of(ClosedPeriod::Month { month: *month }, None, false).into()),
        None => Ok(()),
    }
}

/// An undo looks at the month before the money: a closed one answers `period_closed` even when the
/// bill was paid. The commit checks the same months again, under their keys.
pub async fn refuse_closed(
    repositories: &Repositories,
    months: &[PeriodTouch],
) -> Result<(), UseCaseError> {
    let touched = Changes {
        periods: months.to_vec(),
        ..Changes::default()
    };
    match first_closed_month(repositories, &touched).await? {
        Some(month) => Err(refusal_of(ClosedPeriod::Month { month }, None, false).into()),
        None => Ok(()),
    }
}

/// `check_month` for a write that moves the stock: nothing is refused while the stock lock is off.
pub async fn check_stock_month(
    repositories: &Repositories,
    company_id: Uuid,
    date: NaiveDate,
) -> Result<(), UseCaseError> {
    match PeriodTouch::stock(company_id, date) {
        Some(_) => check_month(repositories, company_id, date).await,
        None => Ok(()),
    }
}

/// The oldest touched month without an account that is a closed month of its company.
pub async fn first_closed_month(
    repositories: &Repositories,
    changes: &Changes,
) -> Result<Option<NaiveDate>, UseCaseError> {
    let mut by_company: BTreeMap<Uuid, Vec<NaiveDate>> = BTreeMap::new();
    for touch in changes
        .periods
        .iter()
        .filter(|touch| touch.account_id.is_none() && touch.is_month_key())
    {
        by_company
            .entry(touch.company_id)
            .or_default()
            .push(touch.month);
    }
    let mut closed = Vec::new();
    for (company_id, months) in by_company {
        closed.extend(closed_months(repositories, company_id, &months).await?);
    }
    Ok(closed.into_iter().min())
}

pub async fn refusal(
    repositories: &Repositories,
    company_id: Uuid,
    closed: ClosedPeriod,
) -> Result<UseCaseError, UseCaseError> {
    let (name, has_bills) = match closed {
        ClosedPeriod::Account { account_id, .. } => (
            repositories
                .accounts
                .find_any(company_id, account_id)
                .await?
                .map(|account| account.name().to_string()),
            !repositories
                .credit_cards
                .of_accounts(company_id, &[account_id])
                .await?
                .is_empty(),
        ),
        ClosedPeriod::Month { .. } => (None, false),
    };
    Ok(refusal_of(closed, name.as_deref(), has_bills).into())
}

/// Commits a write that may touch an account's transactions or a company's month: refused with
/// 422 `period_closed` when a touched (account, date) is under the account's closed horizon or a
/// touched month is closed, before the commit or by the unit of work under the period keys.
///
/// A transaction written on a card with bills without its entry is refused here too (ADR 0053 D4).
pub async fn commit(repositories: &Repositories, changes: Changes) -> Result<bool, UseCaseError> {
    check(repositories, &changes).await?;
    Ok(repositories.unit_of_work.commit(changes).await?)
}

/// What `commit` refuses before it writes.
pub async fn check(repositories: &Repositories, changes: &Changes) -> Result<(), UseCaseError> {
    let saved = saved_transactions(repositories, changes).await?;
    check_bills(repositories, changes, &saved).await?;
    if let Some((company_id, closed)) = first_closed_of(repositories, changes, &saved).await? {
        return Err(refusal(repositories, company_id, closed).await?);
    }
    if let Some(month) = first_closed_month(repositories, changes).await? {
        return Err(refusal_of(ClosedPeriod::Month { month }, None, false).into());
    }
    check_undone_accounts(repositories, changes).await
}

/// ADR 0045 R9.4: commits an account write with this `opening_on`, over the `stored` one of an
/// account that exists. Refused while a live month close of the company is at or after the month of
/// the older of the two (`from`). The unit of work holds the company
/// key (shared) for that horizon, so the lock count never depends on how old `from` is.
pub async fn commit_opening(
    repositories: &Repositories,
    company_id: Uuid,
    stored: Option<NaiveDate>,
    opening_on: NaiveDate,
    mut changes: Changes,
) -> Result<bool, UseCaseError> {
    let from = stored.map_or(opening_on, |stored| stored.min(opening_on));
    if let Some(month) = month_horizon(repositories, company_id, from).await? {
        return Err(opening_month_closed(month, stored));
    }
    changes
        .periods
        .push(PeriodTouch::from_month(company_id, from));
    match commit(repositories, changes).await {
        Err(UseCaseError::PeriodClosed {
            scope: PeriodScope::Month,
            month,
            ..
        }) => Err(opening_month_closed(
            month_horizon(repositories, company_id, from)
                .await?
                .unwrap_or(month),
            stored,
        )),
        other => other,
    }
}
