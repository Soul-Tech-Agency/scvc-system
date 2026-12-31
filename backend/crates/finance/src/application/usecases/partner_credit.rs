//! What a customer paid for a sale stays as his credit instead of going back (FIN-22, user,
//! 2026-12-29). Always a person's choice: nothing here runs by itself.
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Ports, Repositories, rule};
use crate::application::repositories::traits::settlement_repository::PartnerCreditLine;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::title_kind::TitleKind;

/// On only after the credit can be used on another bill, returned and undone: until then nobody
/// could take back a wrong choice.
pub const CUSTOMER_CREDIT_ACTIVE: bool = false;

const ON_SCREEN: &str = "Só uma pessoa, na tela, pode deixar o valor como crédito do cliente.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedPartnerCredit {
    pub line: PartnerCreditLine,
    /// `None` when the member was removed, or to who doesn't see it.
    pub created_by_name: Option<String>,
}

/// Who may keep a payment as a credit: a user who reverses payments, never an integration key nor
/// the assistant.
pub fn require_person(actor: &Actor) -> Result<Uuid, UseCaseError> {
    actor.require("settlement:delete")?;
    let user_id = actor.caller().require_user()?;
    if actor.caller().assistant_connection_id().is_some() {
        return Err(UseCaseError::ForbiddenBecause {
            permission: "settlement:delete",
            message: ON_SCREEN.to_string(),
        });
    }
    Ok(user_id)
}

pub fn unavailable() -> UseCaseError {
    rule(
        "customer_credit_unavailable",
        "Ainda não é possível deixar o valor como crédito do cliente.",
    )
}

/// The next version undoes the use of a credit in the credit itself; this one only shows it.
pub fn settlement_of_credit() -> UseCaseError {
    rule(
        "settlement_of_customer_credit",
        "Esta baixa usou o crédito do cliente. Por enquanto, ela não pode ser estornada.",
    )
}

pub fn transaction_of_credit() -> UseCaseError {
    rule(
        "transaction_of_customer_credit",
        "Este lançamento é a devolução do crédito de um cliente. Por enquanto, ele não pode ser \
         mudado nem removido.",
    )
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
    if !actor.has("change_record:read")
        || actor.user_id().is_none()
        || actor.caller().assistant_connection_id().is_some()
    {
        return Ok(lines
            .into_iter()
            .map(|line| NamedPartnerCredit {
                line: PartnerCreditLine {
                    reason: None,
                    ..line
                },
                created_by_name: None,
            })
            .collect());
    }
    let mut authors: Vec<Uuid> = lines.iter().map(|line| line.credit.created_by).collect();
    authors.sort_unstable();
    authors.dedup();
    let names = ports
        .members
        .company_names(title.company_id(), &authors)
        .await?;
    Ok(lines
        .into_iter()
        .map(|line| NamedPartnerCredit {
            created_by_name: names.get(&line.credit.created_by).cloned(),
            line,
        })
        .collect())
}

#[cfg(test)]
mod tests;
