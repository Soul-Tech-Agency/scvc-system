//! Money that moved on a contract before the bill it pays exists (N9). Always a person's act.
use std::collections::HashMap;

use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::commercial::sale_bill_origins;
use super::contract::kind_name;
use super::payment_load::undone_load_waits;
use super::reversal::waits_only_for_its_payments;
use super::{LabelIds, Repositories, brl, invalid, require_on_screen, rule};
use crate::application::repositories::traits::contract_repository::{
    AdvanceEntry, ContractAdvanceLine,
};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::entities::sale::SaleItem;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::money::value_of;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub mod deduct;
pub mod give_back;
pub mod link;
pub mod register;
pub mod reverse;
pub mod undo_deduction;
pub mod undo_return;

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

/// What the loads' answers show of their bills: how much was settled for who reads titles, and what
/// was or can be deducted for who also reads contracts.
pub fn ask_advances(actor: &Actor, ids: &mut LabelIds) {
    ids.title_money = actor.has("title:read");
    ids.advance_shares = sees_advances(actor);
    if CONTRACT_ADVANCE_ACTIVE && sees_advances(actor) {
        ids.advance_balances = ids.contracts.clone();
    }
}

/// `Adiantamento do contrato de compra 012/2027`.
fn entry_description(what: &str, contract: &Contract) -> String {
    let number = contract
        .number()
        .map(|number| format!(" {}", number.as_str()))
        .unwrap_or_default();
    format!(
        "{what} do contrato de {}{number}",
        kind_name(contract.kind())
    )
}

/// The company's own bank or cash account the money moves in, on a day it takes.
async fn cash_account(
    repositories: &Repositories,
    company_id: Uuid,
    account_id: Uuid,
    day: (&'static str, NaiveDate),
    no_card: &str,
) -> Result<Account, UseCaseError> {
    let account = repositories
        .accounts
        .find(company_id, account_id)
        .await?
        .ok_or(UseCaseError::NotFound("account"))?;
    if account.kind() == AccountKind::Card {
        return Err(invalid("account_id", no_card));
    }
    account.check_date(day.1, day.0)?;
    Ok(account)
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
        Some(AdvanceEntry::Linked) => {
            "Este lançamento é de um adiantamento. Desligue o lançamento do contrato antes."
        }
        Some(AdvanceEntry::Registered) => {
            "Este lançamento é de um adiantamento. Estorne o adiantamento no contrato."
        }
        Some(AdvanceEntry::Returned) => {
            "Este lançamento é a devolução de um adiantamento. Estorne a devolução no contrato."
        }
    };
    Err(rule("transaction_of_contract_advance", message))
}

/// The entry of a live advance or of its return is no cost of a planting.
pub async fn refuse_planting_of_advance(
    repositories: &Repositories,
    company_id: Uuid,
    transaction_id: Uuid,
) -> Result<(), UseCaseError> {
    let entry = repositories
        .contracts
        .advance_of_transaction(company_id, transaction_id)
        .await?;
    if entry.is_none() {
        return Ok(());
    }
    Err(invalid(
        "planting_id",
        "Este lançamento é de um adiantamento de contrato ou da devolução dele, e não entra no custo de um talhão. Deixe o talhão em branco.",
    ))
}

/// Whether what the bill is of was undone: its load, or every load of a fixation.
async fn is_bill_undone(repositories: &Repositories, title: &Title) -> Result<bool, UseCaseError> {
    Ok(waits_only_for_its_payments(repositories, title).await?
        || undone_load_waits(repositories, title).await? == Some(true))
}

/// The contract whose load or fixation the bill is of; `None` for any other bill.
async fn contract_of(
    repositories: &Repositories,
    title: &Title,
) -> Result<Option<Uuid>, UseCaseError> {
    let company_id = title.company_id();
    Ok(match title.origin() {
        TitleOrigin::Purchase(id) => repositories
            .purchases
            .find(company_id, id)
            .await?
            .and_then(|purchase| purchase.contract_id()),
        TitleOrigin::Sale(id) => repositories
            .sales
            .find(company_id, id)
            .await?
            .and_then(|sale| sale.contract_id()),
        TitleOrigin::SaleAllocation(id) => {
            let sales = repositories
                .sales
                .sales_of_allocations(company_id, &[id])
                .await?;
            let sale = match sales.get(&id) {
                Some(sale_id) => repositories.sales.find(company_id, *sale_id).await?,
                None => None,
            };
            sale.and_then(|sale| {
                sale.allocations()
                    .active()
                    .iter()
                    .find(|allocation| allocation.id() == id)
                    .map(|allocation| allocation.target_id())
            })
        }
        TitleOrigin::Fixation(id) => repositories
            .fixations
            .find(company_id, id)
            .await?
            .map(|fixation| fixation.contract_id()),
        _ => None,
    })
}

pub fn balance(lines: &[ContractAdvanceLine]) -> i64 {
    lines.iter().map(ContractAdvanceLine::balance).sum()
}

/// Whether something can still be deducted from the bill, its load aside.
pub fn takes_deduction(title: &Title) -> bool {
    !title.is_reversed() && !title.is_reimbursed() && title.open_amount() > 0
}

/// What the contract of a load has in advance for its bill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillAdvance {
    pub contract: Contract,
    /// Those with something left, the oldest money first.
    pub lines: Vec<ContractAdvanceLine>,
    /// What can be deducted now.
    pub available: i64,
    pub tax_withheld: i64,
}

/// `None` for a bill that takes no deduction, or whose contract has nothing left in advance.
pub async fn bill_advance(
    repositories: &Repositories,
    title: &Title,
) -> Result<Option<BillAdvance>, UseCaseError> {
    let company_id = title.company_id();
    if !takes_deduction(title) {
        return Ok(None);
    }
    let Some(contract_id) = contract_of(repositories, title).await? else {
        return Ok(None);
    };
    let mut lines = repositories
        .contracts
        .advances(company_id, &[contract_id])
        .await?;
    lines.retain(|line| line.balance() > 0);
    if lines.is_empty() || is_bill_undone(repositories, title).await? {
        return Ok(None);
    }
    let Some(contract) = repositories.contracts.find(company_id, contract_id).await? else {
        return Ok(None);
    };
    let tax_withheld = match title.origin() {
        TitleOrigin::Purchase(id) => repositories
            .purchases
            .find(company_id, id)
            .await?
            .and_then(|purchase| purchase.withheld_value()),
        _ => None,
    };
    Ok(Some(BillAdvance {
        contract,
        available: balance(&lines).min(title.open_amount()),
        lines,
        tax_withheld: tax_withheld.unwrap_or(0),
    }))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillToDeduct {
    pub title_id: Uuid,
    /// The day of the load, or of the fixation.
    pub load_on: NaiveDate,
    pub fixation: bool,
    pub due_on: NaiveDate,
    pub open_amount: i64,
}

const BILLS_TO_DEDUCT: usize = 50;

/// The bills of the contract's loads and fixations that take a deduction, the first due first.
pub async fn bills_to_deduct(
    repositories: &Repositories,
    contract: &Contract,
) -> Result<Vec<BillToDeduct>, UseCaseError> {
    let (company_id, id) = (contract.company_id(), contract.id());
    let mut loads: HashMap<TitleOrigin, NaiveDate> = HashMap::new();
    match contract.kind() {
        ContractKind::Purchase => {
            for purchase in repositories.purchases.of_contract(company_id, id).await? {
                if !purchase.is_undone() {
                    let origin = TitleOrigin::Purchase(purchase.id());
                    loads.insert(origin, purchase.purchased_on());
                }
            }
        }
        ContractKind::Sale => {
            let mut sales = repositories.sales.of_contract(company_id, id).await?;
            sales.retain(|sale| !sale.is_undone());
            for fixation in repositories.fixations.of_contract(company_id, id).await? {
                let of_fixation = |item: &SaleItem| item.fixation_id() == Some(fixation.id());
                if sales
                    .iter()
                    .any(|sale| sale.items().iter().any(of_fixation))
                {
                    loads.insert(TitleOrigin::Fixation(fixation.id()), fixation.fixed_on());
                }
            }
            for sale in sales {
                if sale.contract_id() == Some(id) {
                    loads.insert(TitleOrigin::Sale(sale.id()), sale.sold_on());
                }
                for allocation in sale.allocations().active() {
                    if allocation.target_id() == id {
                        let origin = TitleOrigin::SaleAllocation(allocation.id());
                        loads.insert(origin, sale.sold_on());
                    }
                }
            }
        }
    }
    let origins: Vec<TitleOrigin> = loads.keys().copied().collect();
    if origins.is_empty() {
        return Ok(Vec::new());
    }
    let mut bills: Vec<BillToDeduct> = repositories
        .titles
        .by_origins(company_id, &origins)
        .await?
        .iter()
        .filter(|title| takes_deduction(title))
        .filter_map(|title| {
            Some(BillToDeduct {
                title_id: title.id(),
                load_on: *loads.get(&title.origin())?,
                fixation: matches!(title.origin(), TitleOrigin::Fixation(_)),
                due_on: title.next_due_on()?,
                open_amount: title.open_amount(),
            })
        })
        .collect();
    bills.sort_by_key(|bill| (bill.due_on, bill.load_on, bill.title_id));
    bills.truncate(BILLS_TO_DEDUCT);
    Ok(bills)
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

/// Keeps a contract with a live advance, and says how each kind goes: a linked entry is unlinked.
pub async fn refuse_live_advance(
    repositories: &Repositories,
    contract: &Contract,
) -> Result<(), UseCaseError> {
    let mut lines = repositories
        .contracts
        .advances(contract.company_id(), &[contract.id()])
        .await?;
    lines.retain(|line| line.advance.is_live());
    let linked = lines.iter().any(|line| line.advance.linked);
    let registered = lines.iter().any(|line| !line.advance.linked);
    let message = match (registered, linked) {
        (false, false) => return Ok(()),
        (true, false) => {
            "O contrato tem adiantamento e não pode ser removido. Estorne o adiantamento antes."
        }
        (false, true) => {
            "O contrato tem um lançamento ligado como adiantamento e não pode ser removido. Desligue o lançamento do contrato antes."
        }
        (true, true) => {
            "O contrato tem adiantamentos e não pode ser removido. Estorne os adiantamentos registrados e desligue do contrato os lançamentos ligados antes."
        }
    };
    Err(rule("contract_in_use", message))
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
