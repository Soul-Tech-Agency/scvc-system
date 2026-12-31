pub mod from_note;
pub mod get;
pub mod late_note;
pub mod list;
pub mod register;
pub mod reject;
pub mod update;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::commercial::{ContractRequest, SpotRequest};
use crate::application::usecases::contract_advance::ask_advances;
use crate::application::usecases::{LabelIds, invalid};
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpotPriceInput {
    pub board_price_id: Option<Uuid>,
    pub premium: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContractInput {
    pub contract_id: Uuid,
    pub board_price_id: Option<Uuid>,
}

impl SpotPriceInput {
    pub fn request(&self) -> SpotRequest {
        SpotRequest {
            board_price_id: self.board_price_id,
            premium: self.premium,
        }
    }
}

impl ContractInput {
    pub fn request(&self) -> ContractRequest {
        ContractRequest {
            contract_id: self.contract_id,
            board_price_id: self.board_price_id,
        }
    }
}

/// A person chooses the due date of the single bill of a purchase priced without a contract, whose
/// own date holds.
pub fn check_due_on(
    due_on: Option<NaiveDate>,
    purchased_on: NaiveDate,
    without_contract: bool,
    in_installments: bool,
) -> Result<(), UseCaseError> {
    let Some(due_on) = due_on else {
        return Ok(());
    };
    let message = if !without_contract {
        "O vencimento só pode ser escolhido junto com o preço de uma compra sem contrato."
    } else if in_installments {
        "Informe o vencimento ou as parcelas, não os dois."
    } else if due_on < purchased_on {
        "O vencimento não pode ser antes da data da compra."
    } else {
        return Ok(());
    };
    Err(invalid("due_on", message))
}

/// The due date of a purchase's new bill, for its history; `None` when it has installments.
pub fn single_due_on(title: &Title) -> Option<NaiveDate> {
    match title.installments() {
        [single] => Some(single.due_on()),
        _ => None,
    }
}

pub fn purchase_json(purchase: &Purchase) -> serde_json::Value {
    let item = purchase.item();
    json!({
        "id": purchase.id(),
        "company_id": purchase.company_id(),
        "producer_id": purchase.producer_id(),
        "product_id": purchase.product_id(),
        "quantity": purchase.quantity(),
        "purchased_on": purchase.purchased_on(),
        "purchased_at": purchase.purchased_at(),
        "harvest_id": purchase.harvest_id(),
        "spot_price": purchase.spot_price().map(|spot| json!({
            "board_price_id": spot.board_price_id(),
            "board_price": spot.board_price(),
            "premium": spot.premium(),
        })),
        "contract_id": purchase.contract_id(),
        "lousa_reference": purchase.lousa_reference().map(|lousa| json!({
            "board_price_id": lousa.board_price_id,
            "board_price": lousa.board_price,
        })),
        "over_contract": purchase.over_contract().map(|over| json!({
            "contract_price_per_sack": over.contract_price_per_sack,
            "quantity": over.quantity,
            "price_per_sack": over.price_per_sack,
            "value": over.value,
        })),
        "items": [{
            "quantity": item.quantity(),
            "price_per_sack": item.price_per_sack(),
            "board_price_id": item.board_price_id(),
            "value": item.value(),
        }],
        "producer_note": purchase.producer_note().map(|note| note.as_str()),
        "fiscal_note": purchase.fiscal_note().map(|note| json!({
            "invoice_id": note.invoice_id,
            "number": note.number,
        })),
        "withholding_reason": purchase.withholding_reason(),
        "withholdings": purchase
            .withholdings()
            .iter()
            .map(|withholding| json!({
                "tax_id": withholding.tax_id(),
                "name": withholding.name(),
                "rate": withholding.rate().hundredths(),
                "amount": withholding.amount(),
                "status": withholding.status().as_str(),
            }))
            .collect::<Vec<_>>(),
        "status": purchase.status().as_str(),
        "stock_movement_id": purchase.stock_movement_id(),
        "rejection_code": purchase.rejection_code(),
        "created_at": purchase.created_at(),
    })
}

pub fn label_ids<'a>(actor: &Actor, purchases: impl Iterator<Item = &'a Purchase>) -> LabelIds {
    let mut ids = LabelIds::default();
    let commissions = actor.has("commission:read");
    for purchase in purchases {
        if commissions {
            ids.commissions
                .push(CommissionOrigin::Purchase(purchase.id()));
        }
        ids.partners.push(purchase.producer_id());
        ids.products.push(purchase.product_id());
        ids.harvests.extend(purchase.harvest_id());
        ids.contracts.extend(purchase.contract_id());
        ids.board_prices.extend(purchase.item().board_price_id());
        ids.titles.push(TitleOrigin::Purchase(purchase.id()));
    }
    ask_advances(actor, &mut ids);
    ids
}
