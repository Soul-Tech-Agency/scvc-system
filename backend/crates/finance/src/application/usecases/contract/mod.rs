pub mod close;
pub mod figures;
pub mod get;
pub mod list;
pub mod next_number;
pub mod register;
pub mod remove;
pub mod update;

#[cfg(test)]
mod buyers_tests;

use serde_json::json;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::{LabelIds, Repositories, conflict, rule};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use figures::ContractView;

pub const IN_USE: &str = "O contrato já tem compras, vendas ou fixações: o preço, o adicional, a modalidade de pagamento e a safra não mudam mais.";

pub fn number_in_use(kind: ContractKind, number: &ContractNumber) -> UseCaseError {
    let kind = match kind {
        ContractKind::Purchase => "compra",
        ContractKind::Sale => "venda",
    };
    conflict(
        "contract_number_in_use",
        &format!(
            "Já existe um contrato de {kind} com o número {}.",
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

/// Until contracts by value are switched on (#149), one that exists is only read.
pub fn contract_by_value_unavailable() -> UseCaseError {
    rule(
        "contract_by_value_unavailable",
        "Contrato por valor ainda não pode ser alterado nem receber esta venda.",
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
        "barter_purchase_ids": contract.barter_purchase_ids(),
        "additional_buyer_ids": contract.additional_buyer_ids(),
        "created_at": contract.created_at(),
        "deleted_at": contract.deleted_at(),
    })
}

pub fn detail_label_ids(actor: &Actor, view: &ContractView) -> LabelIds {
    let mut ids = label_ids(std::iter::once(view));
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
        for attachment in &view.attachments {
            ids.members.push(attachment.uploaded_by());
            ids.members
                .extend(attachment.removal().map(|removal| removal.removed_by));
        }
    }
    ids
}
