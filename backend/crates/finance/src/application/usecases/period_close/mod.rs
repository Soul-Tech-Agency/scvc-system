pub mod close;
pub mod reopen;
pub mod settings;

use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{brl, conflict, rule};
use crate::application::usecases::bank_statement::reconciliation::not_ended;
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

pub(crate) fn refusal(block: CloseBlock, month: NaiveDate) -> UseCaseError {
    match block {
        CloseBlock::PeriodAlreadyClosed => already_closed(month),
        CloseBlock::PeriodNotEnded => not_ended(month),
        CloseBlock::FirstCloseMonthMissing => rule(
            "first_close_month_missing",
            "Escolha o primeiro mês de fechamento desta conta.",
        ),
        CloseBlock::PeriodCloseOrder { month: Some(next) } => rule(
            "period_close_order",
            &format!("Feche {} desta conta antes.", format_month(next)),
        ),
        CloseBlock::PeriodCloseOrder { month: None } => rule(
            "period_close_order",
            "Esta conta só fecha a partir do primeiro mês escolhido nas configurações.",
        ),
        CloseBlock::StatementMissing => {
            rule("period_not_reconciled", "Envie o extrato para conciliar.")
        }
        CloseBlock::StatementBalanceMissing => {
            rule("period_not_reconciled", "Informe o saldo do extrato.")
        }
        CloseBlock::PeriodNotReconciled { differences: 1, .. } => {
            rule("period_not_reconciled", "Ainda há 1 diferença.")
        }
        CloseBlock::PeriodNotReconciled {
            differences: 0,
            difference,
        } => rule(
            "period_not_reconciled",
            &format!(
                "O saldo do sistema difere do extrato em {}.",
                brl(difference.saturating_abs())
            ),
        ),
        CloseBlock::PeriodNotReconciled { differences, .. } => rule(
            "period_not_reconciled",
            &format!("Ainda há {differences} diferenças."),
        ),
    }
}

#[cfg(test)]
mod tests;
