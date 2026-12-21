pub mod close;
pub mod month;
pub mod months;
pub mod reopen;
pub mod settings;

use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{brl, conflict, rule};
use crate::application::repositories::traits::month_close_repository::{
    MonthAccount, MonthCloseRepository,
};
use crate::application::usecases::bank_statement::reconciliation::not_ended;
use crate::enterprise::entities::bank_statement::last_day;
use crate::enterprise::statement::close_check::CloseBlock;
use crate::enterprise::value_objects::calendar::format_month;

pub const OWNER: &str = "owner";

pub(crate) fn require_owner_user(actor: &Actor) -> Result<Uuid, UseCaseError> {
    let user_id = actor.caller().require_user()?;
    if actor.caller().assistant_connection_id().is_some() {
        return Err(UseCaseError::Forbidden(OWNER));
    }
    actor.require_owner()?;
    Ok(user_id)
}

pub(crate) async fn removed_account(
    months: &dyn MonthCloseRepository,
    company_id: Uuid,
    account_id: Uuid,
    month: NaiveDate,
) -> Result<Option<MonthAccount>, UseCaseError> {
    Ok(months
        .record(company_id, month, last_day(month))
        .await?
        .accounts
        .into_iter()
        .find(|account| account.id == account_id && account.removed))
}

pub(crate) fn month_text(month: NaiveDate) -> String {
    month.format("%Y-%m").to_string()
}

pub(crate) fn already_closed(month: NaiveDate) -> UseCaseError {
    conflict(
        "period_already_closed",
        &format!("Essa conta já estava fechada em {}.", format_month(month)),
    )
}

pub(crate) fn not_closed() -> UseCaseError {
    conflict("period_not_closed", "Essa conta já tinha sido reaberta.")
}

pub(crate) fn settings_locked() -> UseCaseError {
    rule(
        "close_settings_locked",
        "Não dá para mudar com meses fechados. Reabra a conta antes.",
    )
}

fn refused(code: &'static str, message: String) -> UseCaseError {
    UseCaseError::CloseRefused {
        code,
        message,
        month: None,
        differences: None,
        difference_cents: None,
        open_accounts: None,
    }
}

pub(crate) fn incomplete_period(error: DomainError, month: NaiveDate) -> UseCaseError {
    match error {
        DomainError::Rule {
            code: code @ "statement_incomplete_period",
            message,
        } => UseCaseError::CloseRefused {
            code,
            message,
            month: Some(month),
            differences: None,
            difference_cents: None,
            open_accounts: None,
        },
        other => other.into(),
    }
}

pub(crate) fn counted_differs(counted: i64, system: i64) -> UseCaseError {
    refused(
        "counted_balance_differs",
        format!(
            "O saldo contado ({}) difere do saldo do sistema ({}). Acerte os lançamentos antes de fechar.",
            brl(counted),
            brl(system)
        ),
    )
}

pub(crate) fn refusal(block: CloseBlock, month: NaiveDate) -> UseCaseError {
    match block {
        CloseBlock::PeriodAlreadyClosed => already_closed(month),
        CloseBlock::PeriodNotEnded => not_ended(month),
        CloseBlock::FirstCloseMonthMissing => rule(
            "first_close_month_missing",
            "Escolha o primeiro mês a fechar desta conta.",
        ),
        CloseBlock::PeriodCloseOrder { month: Some(next) } => UseCaseError::CloseRefused {
            code: "period_close_order",
            message: format!("Feche {} desta conta antes.", format_month(next)),
            month: Some(next),
            differences: None,
            difference_cents: None,
            open_accounts: None,
        },
        CloseBlock::PeriodCloseOrder { month: None } => refused(
            "period_close_order",
            "Esta conta só fecha a partir do primeiro mês escolhido nas configurações.".to_string(),
        ),
        CloseBlock::StatementMissing => refused(
            "period_not_reconciled",
            "Envie o extrato para conciliar.".to_string(),
        ),
        CloseBlock::StatementBalanceMissing => refused(
            "period_not_reconciled",
            "Informe o saldo do extrato.".to_string(),
        ),
        CloseBlock::PeriodNotReconciled {
            differences,
            difference,
        } => UseCaseError::CloseRefused {
            code: "period_not_reconciled",
            message: match differences {
                0 => format!(
                    "O saldo do sistema difere do extrato em {}.",
                    brl(difference.saturating_abs())
                ),
                1 => "Ainda há 1 diferença.".to_string(),
                many => format!("Ainda há {many} diferenças."),
            },
            month: None,
            differences: Some(i64::try_from(differences).unwrap_or(i64::MAX)),
            difference_cents: Some(difference),
            open_accounts: None,
        },
    }
}

#[cfg(test)]
mod tests;
