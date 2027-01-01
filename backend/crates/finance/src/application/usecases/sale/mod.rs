pub mod automatic;
pub mod cancel;
pub mod get;
pub mod invoiced;
#[cfg(test)]
mod legacy_money_tests;
pub mod list;
pub mod lousa;
#[cfg(test)]
mod lousa_tests;
pub mod price_waiting;
pub mod reallocation;
pub mod set_allocations;
pub mod suggestion;
pub mod update;

use serde_json::json;
use shared_kernel::Actor;

use crate::application::usecases::LabelIds;
use crate::application::usecases::commercial::sale_title_origins;
use crate::application::usecases::contract_advance::ask_advances;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;

pub fn sale_json(sale: &Sale) -> serde_json::Value {
    let allocations: Vec<serde_json::Value> = sale
        .allocations()
        .active()
        .iter()
        .map(|allocation| {
            json!({
                "id": allocation.id(),
                "contract_id": allocation.target_id(),
                "quantity": allocation.quantity(),
                "position": allocation.position(),
            })
        })
        .collect();
    let items: Vec<serde_json::Value> = sale
        .items()
        .iter()
        .map(|item| {
            json!({
                "quantity": item.quantity(),
                "price_per_sack": item.price_per_sack(),
                "fixation_id": item.fixation_id(),
                "board_price_id": item.board_price_id(),
                "value": item.value(),
            })
        })
        .collect();
    json!({
        "id": sale.id(),
        "company_id": sale.company_id(),
        "movement_id": sale.movement_id(),
        "movement_kind": sale.movement_kind().as_str(),
        "ticket_id": sale.ticket_id(),
        "buyer_id": sale.buyer_id(),
        "product_id": sale.product_id(),
        "quantity": sale.quantity(),
        "sold_on": sale.sold_on(),
        "occurred_at": sale.occurred_at(),
        "harvest_id": sale.harvest_id(),
        "price_per_sack": sale.price_per_sack(),
        "contract_id": sale.contract_id(),
        "allocations": allocations,
        "items": items,
        "status": sale.status().as_str(),
        "created_at": sale.created_at(),
    })
}

pub fn label_ids<'a>(actor: &Actor, sales: impl Iterator<Item = &'a Sale>) -> LabelIds {
    let mut ids = LabelIds::default();
    let commissions = actor.has("commission:read");
    for sale in sales {
        if commissions {
            ids.commissions.push(CommissionOrigin::Sale(sale.id()));
            ids.commissions.extend(
                sale.allocations()
                    .active()
                    .iter()
                    .map(|allocation| CommissionOrigin::SaleAllocation(allocation.id())),
            );
        }
        ids.partners.extend(sale.buyer_id());
        ids.products.push(sale.product_id());
        ids.harvests.extend(sale.harvest_id());
        ids.contracts.extend(sale.allocated_contract_ids());
        ids.contract_deliveries
            .extend(sale.allocated_contract_ids());
        ids.tickets.extend(sale.ticket_id());
        for item in sale.items() {
            ids.board_prices.extend(item.board_price_id());
            ids.fixations.extend(item.fixation_id());
        }
        ids.titles.extend(sale_title_origins(sale));
    }
    ask_advances(actor, &mut ids);
    ids
}

#[cfg(test)]
mod split_cases;
