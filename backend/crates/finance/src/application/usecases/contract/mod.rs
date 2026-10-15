pub mod close;
pub mod figures;
pub mod get;
pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::json;

use crate::application::usecases::LabelIds;
use crate::enterprise::entities::contract::Contract;

pub const IN_USE: &str = "O contrato já tem compras, vendas ou fixações: o preço, o adicional, a modalidade de pagamento e a safra não mudam mais.";

pub fn contract_json(contract: &Contract) -> serde_json::Value {
    json!({
        "id": contract.id(),
        "company_id": contract.company_id(),
        "kind": contract.kind().as_str(),
        "partner_id": contract.partner_id(),
        "product_id": contract.product_id(),
        "harvest_id": contract.harvest_id(),
        "quantity": contract.quantity(),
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
        "created_at": contract.created_at(),
        "deleted_at": contract.deleted_at(),
    })
}

pub fn label_ids<'a>(contracts: impl Iterator<Item = &'a Contract>) -> LabelIds {
    let mut ids = LabelIds::default();
    for contract in contracts {
        ids.partners.push(contract.partner_id());
        ids.products.push(contract.product_id());
        ids.harvests.push(contract.harvest_id());
    }
    ids
}
