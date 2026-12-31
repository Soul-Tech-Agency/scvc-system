pub mod matches;
pub mod post_line;
pub mod read_gate;
pub mod reconciliation;
pub mod retention;
pub mod set_balance;
pub mod upload;

use shared_kernel::{Actor, PeriodScope, UseCaseError};

use super::rule;
use crate::application::repositories::traits::bank_statement_repository::StatementWrite;
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::bank_statement::BankStatement;
use crate::enterprise::value_objects::calendar::format_month;

pub const UPLOAD: &str = "bank_statement:create";
pub const RECONCILE: &str = "bank_statement:reconcile";
pub const TRANSACTION_READ: &str = "transaction:read";
pub const ACCOUNT_READ: &str = "account:read";

pub(crate) fn require_person(actor: &Actor) -> Result<uuid::Uuid, UseCaseError> {
    let user_id = actor.caller().require_user()?;
    if actor.caller().assistant_connection_id().is_some() {
        return Err(UseCaseError::Forbidden(UPLOAD));
    }
    Ok(user_id)
}

pub(crate) fn period_closed(account: &Account, statement: &BankStatement) -> UseCaseError {
    UseCaseError::PeriodClosed {
        message: format!(
            "A conta {} está fechada em {}. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta.",
            account.name(),
            format_month(statement.month())
        ),
        scope: PeriodScope::Account,
        month: statement.month(),
        account_id: Some(account.id()),
    }
}

pub(crate) fn written<T>(
    write: StatementWrite<T>,
    account: &Account,
    statement: &BankStatement,
) -> Result<T, UseCaseError> {
    match write {
        StatementWrite::Done(value) => Ok(value),
        StatementWrite::PeriodClosed => Err(period_closed(account, statement)),
        StatementWrite::NotExpected => Err(statement_not_expected()),
    }
}

pub(crate) fn statement_not_expected() -> UseCaseError {
    rule(
        "statement_not_expected",
        "Esta conta está marcada como sem extrato.",
    )
}

#[cfg(test)]
mod reconciliation_tests;
