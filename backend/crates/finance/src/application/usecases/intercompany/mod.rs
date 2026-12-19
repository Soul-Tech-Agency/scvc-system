//! The payment that writes in two companies (ADR 0025 S1-B: Decision 3, Delta 1 D1.1/D1.4/D1.5/
//! D1.6, Delta 2 D2.2/D2.3, Delta 3b, Delta 4). B, the expense's company, pays its payable with an
//! account A offered to it; one commit writes B's settlement and payable, and A's `Out` and
//! receivable. Only names cross the companies.
pub mod list;
pub mod register;
pub mod remove;
#[cfg(test)]
mod tests;

use shared_kernel::{RepositoryError, UseCaseError};

use crate::application::repositories::traits::unit_of_work::{
    OFFER_GONE, PAYMENT_GONE, PAYMENT_SETTLED, closed_period_of,
};
use crate::application::usecases::period_lock::intercompany_closed;
use crate::application::usecases::{invalid, rule};

pub const ACCOUNT_NOT_OFFERED: &str = "Esta conta não está disponível para esta companhia.";
pub const PAYABLE_ONLY: &str = "Só contas a pagar podem ser pagas com a conta de outra companhia.";
pub const TITLE_OWN_ACCOUNT: &str =
    "Dê baixa no acerto entre as companhias com uma conta da própria companhia.";
pub const BEFORE_OPENING: &str = "A data é anterior à abertura desta conta.";
pub const TITLE_HAS_SETTLEMENTS: &str =
    "O acerto entre as companhias já tem baixas. Estorne-as antes.";
pub const SIDE_PURGED: &str =
    "A outra companhia foi excluída; este pagamento não pode mais ser estornado.";
pub const TRANSACTION_FROM_PAYMENT: &str =
    "Este lançamento é de um pagamento para outra companhia: estorne pelo pagamento.";

/// The one answer for an offer withdrawn, a link removed, a removed account or company, and two
/// companies that no longer share an owner (D1.1, D1.4: no new oracle).
pub fn account_not_offered() -> UseCaseError {
    rule("account_not_offered", ACCOUNT_NOT_OFFERED)
}

fn payable_only() -> UseCaseError {
    rule("intercompany_payable_only", PAYABLE_ONLY)
}

fn title_own_account() -> UseCaseError {
    rule("intercompany_title_own_account", TITLE_OWN_ACCOUNT)
}

/// D1.4: without A's opening date.
fn before_opening() -> UseCaseError {
    invalid("settled_on", BEFORE_OPENING)
}

fn title_has_settlements() -> UseCaseError {
    rule("intercompany_title_has_settlements", TITLE_HAS_SETTLEMENTS)
}

fn side_purged() -> UseCaseError {
    rule("intercompany_payment_side_purged", SIDE_PURGED)
}

pub fn transaction_from_payment() -> UseCaseError {
    rule(
        "transaction_from_intercompany_payment",
        TRANSACTION_FROM_PAYMENT,
    )
}

fn is_conflict(error: &RepositoryError, name: &str) -> bool {
    matches!(error, RepositoryError::Conflict(found) if found == name)
}

fn commit_error(error: RepositoryError) -> UseCaseError {
    if closed_period_of(&error).is_some() {
        intercompany_closed()
    } else if is_conflict(&error, OFFER_GONE) {
        account_not_offered()
    } else if is_conflict(&error, PAYMENT_GONE) {
        UseCaseError::NotFound("intercompany_payment")
    } else if is_conflict(&error, PAYMENT_SETTLED) {
        title_has_settlements()
    } else {
        error.into()
    }
}
