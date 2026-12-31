//! Money that moved on a contract before the bill it pays exists (N9). Always a person's act.
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::commercial::sale_bill_origins;
use super::{Repositories, brl, require_on_screen, rule};
use crate::application::repositories::traits::contract_repository::ContractAdvanceLine;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::money::value_of;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub mod deduct;
pub mod link;
pub mod register;
pub mod reverse;
pub mod undo_deduction;

/// On only in a release after the one that first reads the advances and their offsets: the version
/// before that one can't read them, and there would be no way back.
pub const CONTRACT_ADVANCE_ACTIVE: bool = false;

const ON_SCREEN: &str =
    "Só uma pessoa, na tela, pode registrar ou estornar um adiantamento de contrato.";

/// Registering is a payment, `settlement:create`; undoing it, `settlement:delete`. Both show the
/// contract's figures.
pub(super) fn require_person(
    actor: &Actor,
    permission: &'static str,
) -> Result<Uuid, UseCaseError> {
    actor.require("contract:read")?;
    actor.require("title:read")?;
    require_on_screen(actor, permission, ON_SCREEN)
}

pub fn unavailable() -> UseCaseError {
    rule(
        "contract_advance_unavailable",
        "O adiantamento de contrato ainda não está disponível.",
    )
}

pub fn sees_advances(actor: &Actor) -> bool {
    actor.has("contract:read") && actor.has("title:read")
}

pub fn settlement_of_advance() -> UseCaseError {
    rule(
        "settlement_of_contract_advance",
        "Esta baixa é um abatimento de adiantamento. Desfaça o abatimento no contrato.",
    )
}

/// Refuses to touch, in the account's screen, the entry of a live advance or of its return.
pub async fn refuse_entry_of_advance(
    repositories: &Repositories,
    company_id: Uuid,
    transaction_id: Uuid,
) -> Result<(), UseCaseError> {
    let message = match repositories
        .contracts
        .advance_of_transaction(company_id, transaction_id)
        .await?
    {
        None => return Ok(()),
        Some(true) => {
            "Este lançamento é de um adiantamento. Desligue o lançamento do contrato antes."
        }
        Some(false) => "Este lançamento é de um adiantamento. Estorne o adiantamento no contrato.",
    };
    Err(rule("transaction_of_contract_advance", message))
}

pub async fn has_live_advance(
    repositories: &Repositories,
    contract: &Contract,
) -> Result<bool, UseCaseError> {
    Ok(repositories
        .contracts
        .advances(contract.company_id(), &[contract.id()])
        .await?
        .iter()
        .any(|line| line.advance.is_live()))
}

/// A question, never a refusal: the person sees by how much it passes and confirms.
async fn ask_above_contract(
    repositories: &Repositories,
    contract: &Contract,
    amount: i64,
    confirmed: bool,
) -> Result<(), UseCaseError> {
    if !confirmed
        && let Some(left) = left_to_advance(repositories, contract).await?
        && amount > left
    {
        return Err(rule(
            "advance_above_contract",
            &format!(
                "Este adiantamento passa em {} o que falta do contrato. Confirme para registrar assim.",
                brl(amount - left)
            ),
        ));
    }
    Ok(())
}

/// What the contract may still take in advance: its open bills, plus what is missing at the
/// contract's price, less what was already advanced and not used. `None` while part of it has no
/// price.
async fn left_to_advance(
    repositories: &Repositories,
    contract: &Contract,
) -> Result<Option<i64>, UseCaseError> {
    let (company_id, id) = (contract.company_id(), contract.id());
    let totals = repositories
        .contracts
        .totals(company_id, &[id])
        .await?
        .remove(&id)
        .unwrap_or_default();
    let missing = match contract.missing_value(totals.delivered_value) {
        Some(value) => value,
        None => {
            let missing = contract.missing(totals.delivered).unwrap_or(0);
            let price = match (contract.pricing(), contract.kind()) {
                (Pricing::Fixed(price), _) => Some(price),
                (_, ContractKind::Sale) => totals
                    .fixation_average_price
                    .filter(|_| totals.fixed >= contract.quantity().unwrap_or(0))
                    .filter(|_| totals.unpriced_delivered == 0),
                (_, ContractKind::Purchase) => totals
                    .average_price
                    .filter(|_| missing == 0 && totals.priced_quantity >= totals.delivered),
            };
            let Some(price) = price else {
                return Ok(None);
            };
            if missing > 0 {
                value_of(missing, price)?
            } else {
                0
            }
        }
    };
    let origins = match contract.kind() {
        ContractKind::Purchase => repositories
            .purchases
            .of_contract(company_id, id)
            .await?
            .iter()
            .map(Purchase::id)
            .map(TitleOrigin::Purchase)
            .collect(),
        ContractKind::Sale => sale_bill_origins(repositories, company_id, id).await?,
    };
    let open: i64 = repositories
        .titles
        .by_origins(company_id, &origins)
        .await?
        .iter()
        .map(Title::open_amount)
        .sum();
    let balance: i64 = repositories
        .contracts
        .advances(company_id, &[id])
        .await?
        .iter()
        .map(ContractAdvanceLine::balance)
        .sum();
    Ok(Some((missing + open - balance).max(0)))
}

#[cfg(test)]
mod tests;
