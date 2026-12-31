pub mod close;
pub mod figures;
pub mod get;
pub mod list;
pub mod next_number;
pub mod notices;
pub mod register;
pub mod remove;
pub mod reopen;
pub mod restore;
pub mod tolerate;
pub mod update;

#[cfg(test)]
mod buyers_tests;
#[cfg(test)]
mod by_value_tests;
#[cfg(test)]
mod close_short_tests;

use serde_json::json;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::{LabelIds, Repositories, conflict, hundredths, rule};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::contract_shortfall::ContractShortfall;
use crate::enterprise::value_objects::money::{GRAMS_PER_SACK, round_div};
use figures::ContractView;

pub const IN_USE: &str = "O contrato já tem compras, vendas ou fixações: o preço, o adicional, a modalidade de pagamento e a safra não mudam mais.";

pub(super) fn kind_name(kind: ContractKind) -> &'static str {
    match kind {
        ContractKind::Purchase => "compra",
        ContractKind::Sale => "venda",
    }
}

/// The description of the title that charges `missing` grams of a contract closed short (#148).
pub fn shortfall_description(contract: &Contract, missing: i64) -> String {
    let number = contract
        .number()
        .map(|number| format!(" {}", number.as_str()))
        .unwrap_or_default();
    let sacks = round_div(i128::from(missing) * 100, GRAMS_PER_SACK).unsigned_abs();
    format!(
        "Diferença do contrato de {}{number}: {} sc não entregues",
        kind_name(contract.kind()),
        hundredths(u64::try_from(sacks).unwrap_or(u64::MAX)),
    )
}

fn shortfall_json(shortfall: ContractShortfall) -> serde_json::Value {
    json!({
        "owed_by": shortfall.owed_by.as_str(),
        "quantity": shortfall.quantity,
        "contract_price": shortfall.contract_price,
        "board_price": shortfall.board_price,
        "suggested_amount": shortfall.suggested_amount,
        "amount": shortfall.amount,
    })
}

pub fn number_in_use(kind: ContractKind, number: &ContractNumber) -> UseCaseError {
    conflict(
        "contract_number_in_use",
        &format!(
            "Já existe um contrato de {} com o número {}.",
            kind_name(kind),
            number.as_str()
        ),
    )
}

pub async fn ensure_number_free(
    repositories: &Repositories,
    company_id: Uuid,
    kind: ContractKind,
    number: &ContractNumber,
    except: Option<Uuid>,
) -> Result<(), UseCaseError> {
    if repositories
        .contracts
        .number_taken(company_id, kind, number, except)
        .await?
    {
        return Err(number_in_use(kind, number));
    }
    Ok(())
}

/// The contract even when it was removed: only its page, its signed copies and its way back read it.
pub async fn find_even_removed(
    repositories: &Repositories,
    company_id: Uuid,
    id: Uuid,
) -> Result<Contract, UseCaseError> {
    repositories
        .contracts
        .find_many(company_id, &[id])
        .await?
        .pop()
        .ok_or(UseCaseError::NotFound("contract"))
}

/// Whether a contract by value (#149) can be registered and updated; switched off, one that exists
/// is only read. Going back is only to a version that reads it.
pub const CONTRACTS_BY_VALUE_OPEN: bool = true;

pub fn contract_by_value_unavailable() -> UseCaseError {
    rule(
        "contract_by_value_unavailable",
        "Contrato por valor ainda não pode ser registrado nem alterado.",
    )
}

pub fn contract_json(contract: &Contract) -> serde_json::Value {
    json!({
        "id": contract.id(),
        "company_id": contract.company_id(),
        "kind": contract.kind().as_str(),
        "number": contract.number().map(ContractNumber::as_str),
        "partner_id": contract.partner_id(),
        "product_id": contract.product_id(),
        "harvest_id": contract.harvest_id(),
        "quantity": contract.quantity(),
        "agreed_value": contract.agreed_value(),
        "pricing": contract.pricing().as_str(),
        "price_per_sack": contract.pricing().price_per_sack(),
        "premium": contract.premium(),
        "payment_modality": contract.payment().modality().as_str(),
        "payment_term_days": contract.payment().term_days(),
        "payment_due_on": contract.payment().due_on(),
        "delivery_from": contract.delivery_from(),
        "delivery_until": contract.delivery_until(),
        "notes": contract.notes(),
        "closed_at": contract.closed_at(),
        "shortfall": contract.shortfall().map(shortfall_json),
        "barter_purchase_ids": contract.barter_purchase_ids(),
        "additional_buyer_ids": contract.additional_buyer_ids(),
        "created_at": contract.created_at(),
        "deleted_at": contract.deleted_at(),
    })
}

pub fn detail_label_ids(actor: &Actor, view: &ContractView) -> LabelIds {
    let mut ids = label_ids(std::iter::once(view));
    let lines = view.advances.as_deref().unwrap_or_default();
    for line in lines {
        ids.members.push(line.advance.created_by);
        ids.members
            .extend(line.advance.reversed.as_ref().map(|reversed| reversed.by));
        for used in &line.moves {
            ids.members.push(used.entry.created_by);
            ids.members
                .extend(used.entry.reversed.as_ref().map(|reversed| reversed.by));
        }
    }
    if actor.has("account:read") {
        ids.accounts.extend(lines.iter().flat_map(|line| {
            let returns = line.moves.iter().filter_map(|used| used.account_id);
            std::iter::once(line.account_id).chain(returns)
        }));
    }
    if view.contract.kind() != ContractKind::Sale {
        return ids;
    }
    let buyers = view.contract.buyer_ids();
    ids.partners.extend(buyers.iter().copied());
    if actor.has("partner:read") {
        ids.documents.extend(buyers);
    }
    ids
}

pub fn label_ids<'a>(views: impl Iterator<Item = &'a ContractView>) -> LabelIds {
    let mut ids = LabelIds::default();
    for view in views {
        let contract = &view.contract;
        ids.partners.push(contract.partner_id());
        ids.products.push(contract.product_id());
        ids.harvests.push(contract.harvest_id());
        ids.partners.extend(
            view.brokerage
                .as_ref()
                .map(|brokerage| brokerage.broker_id()),
        );
        ids.members.extend(view.tolerated.map(|stamp| stamp.by));
        ids.members
            .extend(view.removal.as_ref().and_then(|removal| removal.by));
        for attachment in &view.attachments {
            ids.members.push(attachment.uploaded_by());
            ids.members
                .extend(attachment.removal().map(|removal| removal.removed_by));
        }
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    #[test]
    fn the_charge_is_described_by_its_contract_and_the_missing_sacas() {
        let kit = Kit::new();
        let contract = |kind| {
            kit.contract(
                kind,
                1_500,
                Pricing::Fixed(11_000),
                PaymentModality::OnDelivery,
                None,
                None,
            )
        };
        let mut purchase = contract(ContractKind::Purchase);
        purchase.set_number(ContractNumber::new("004/2026").unwrap());
        let mut sale = contract(ContractKind::Sale);
        sale.set_number(ContractNumber::new("CT-7781").unwrap());

        assert_eq!(
            shortfall_description(&purchase, sacks(300)),
            "Diferença do contrato de compra 004/2026: 300,00 sc não entregues"
        );
        assert_eq!(
            shortfall_description(&sale, sacks(1_300) + 30_000),
            "Diferença do contrato de venda CT-7781: 1.300,50 sc não entregues"
        );
    }
}
