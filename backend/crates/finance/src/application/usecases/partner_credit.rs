//! What a customer paid for a sale stays as his credit instead of going back (FIN-22, user,
//! 2026-12-29). Always a person's choice: nothing here runs by itself.
use std::collections::HashMap;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::reversal::waits_only_for_its_payments;
use super::{Ports, Repositories, require_on_screen, rule};
use crate::application::repositories::traits::settlement_repository::PartnerCreditLine;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::title_kind::TitleKind;

pub mod give_back;
pub mod undo;
pub mod use_on_bill;

/// On only in a release after the one that first reads the used and the returned credit: the version
/// before that one can't read their rows, and there would be no way back.
pub const CUSTOMER_CREDIT_ACTIVE: bool = false;

const ON_SCREEN: &str =
    "Só uma pessoa, na tela, pode deixar, usar ou devolver o crédito do cliente.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedPartnerCredit {
    pub line: PartnerCreditLine,
    /// Who kept, used, returned or undid; empty to who doesn't see it, without the members removed.
    pub names: HashMap<Uuid, String>,
    /// Whether the caller may pay this bill with what is left of it, or give it back, now.
    pub can_use: bool,
    pub can_return: bool,
    /// The returns are entries of an account: only who reads those sees them. The balance counts them.
    pub sees_returns: bool,
}

/// Who may act on a credit: a user with the permission, never an integration key nor the assistant.
/// Keeping, returning and undoing ask for `settlement:delete`; using it on a bill is a payment of
/// that bill, `settlement:create`.
pub fn require_person(actor: &Actor, permission: &'static str) -> Result<Uuid, UseCaseError> {
    require_on_screen(actor, permission, ON_SCREEN)
}

/// Keeping a credit and returning it ask for `transaction:read` too: who can't see the entry of the
/// return could leave a credit and never return it.
pub fn require_keeper(actor: &Actor) -> Result<Uuid, UseCaseError> {
    let user_id = require_person(actor, "settlement:delete")?;
    actor.require("transaction:read")?;
    Ok(user_id)
}

pub fn unavailable() -> UseCaseError {
    rule(
        "customer_credit_unavailable",
        "O crédito do cliente ainda não está disponível.",
    )
}

pub fn settlement_of_credit() -> UseCaseError {
    rule(
        "settlement_of_customer_credit",
        "Esta baixa usou o crédito do cliente. Desfaça o uso em Crédito do cliente.",
    )
}

pub fn transaction_of_credit() -> UseCaseError {
    rule(
        "transaction_of_customer_credit",
        "Este lançamento é a devolução do crédito de um cliente. Desfaça a devolução em Crédito do cliente.",
    )
}

/// A move never takes more than what is left of its credit.
fn check_left(line: &PartnerCreditLine, amount: i64) -> Result<(), UseCaseError> {
    if amount > line.balance() {
        return Err(rule(
            "customer_credit_exceeded",
            &format!(
                "O valor é maior que o saldo do crédito, que é de {}.",
                super::brl(line.balance())
            ),
        ));
    }
    Ok(())
}

async fn credit_of(
    repositories: &Repositories,
    actor: &Actor,
    id: Uuid,
) -> Result<PartnerCreditLine, UseCaseError> {
    repositories
        .settlements
        .partner_credit(actor.company_id(), id)
        .await?
        .ok_or(UseCaseError::NotFound("customer_credit"))
}

/// The credits of the customer of this receivable. Why and by whom each was kept goes only to who
/// could already read it in the audit: a user with `change_record:read`, not through the assistant.
pub async fn credits_of_title(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    title: &Title,
) -> Result<Vec<NamedPartnerCredit>, UseCaseError> {
    let Some(partner_id) = title
        .partner_id()
        .filter(|_| title.kind() == TitleKind::Receivable)
    else {
        return Ok(Vec::new());
    };
    let lines = repositories
        .settlements
        .partner_credits(title.company_id(), partner_id)
        .await?;
    if lines.is_empty() {
        return Ok(Vec::new());
    }
    let sees_returns = actor.has("transaction:read");
    if !actor.has("change_record:read")
        || actor.user_id().is_none()
        || actor.caller().assistant_connection_id().is_some()
    {
        return Ok(lines
            .into_iter()
            .map(|mut line| {
                line.reason = None;
                for used in &mut line.moves {
                    if let Some(undone) = &mut used.entry.undone {
                        undone.reason = None;
                    }
                }
                NamedPartnerCredit {
                    line,
                    names: HashMap::new(),
                    can_use: false,
                    can_return: false,
                    sees_returns,
                }
            })
            .collect());
    }
    let mut authors: Vec<Uuid> = lines
        .iter()
        .flat_map(|line| {
            let moves = line.moves.iter().map(|used| &used.entry);
            moves
                .flat_map(|entry| [Some(entry.created_by), entry.undone.as_ref().map(|u| u.by)])
                .flatten()
                .chain([line.credit.created_by])
        })
        .collect();
    authors.sort_unstable();
    authors.dedup();
    let names = ports
        .members
        .company_names(title.company_id(), &authors)
        .await?;
    Ok(lines
        .into_iter()
        .map(|line| NamedPartnerCredit {
            names: names.clone(),
            line,
            can_use: false,
            can_return: false,
            sees_returns,
        })
        .collect())
}

/// Tells of each credit with a balance whether the caller may use it on this bill or return it.
pub async fn allow_moves(
    repositories: &Repositories,
    actor: &Actor,
    title: &Title,
    credits: &mut [NamedPartnerCredit],
) -> Result<(), UseCaseError> {
    let can_use = require_person(actor, "settlement:create").is_ok()
        && title.open_amount() > 0
        && !title.origin().is_intercompany()
        && !waits_only_for_its_payments(repositories, title).await?;
    let can_return = require_keeper(actor).is_ok();
    for credit in credits {
        let left = credit.line.balance() > 0;
        credit.can_use = left && can_use;
        credit.can_return = left && can_return;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
