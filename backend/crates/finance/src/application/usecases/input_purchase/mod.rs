pub mod alike;
pub mod close_rest;
#[cfg(test)]
mod from_note_tests;
pub mod get;
pub mod list;
pub mod receive;
pub mod register;
pub mod reject_receipt;
pub mod reopen_rest;
pub mod undo;

use std::collections::HashMap;

use serde_json::json;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use self::undo::purchase_changed;
use crate::application::usecases::{LabelIds, Repositories, rule};
use crate::enterprise::entities::input_delivery::Deliveries;
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// Registering a purchase whose goods didn't come yet. Turned on one release after everything that
/// reads such a purchase is live.
pub const INPUT_RECEIPT_ACTIVE: bool = false;

/// A purchase whose goods may still come, as the person saw it, and what came of it so far.
async fn find_waiting(
    repositories: &Repositories,
    company_id: Uuid,
    id: Uuid,
    version: i64,
) -> Result<(InputPurchase, Deliveries), UseCaseError> {
    let purchase = repositories
        .input_purchases
        .find(company_id, id)
        .await?
        .ok_or(UseCaseError::NotFound("input_purchase"))?;
    if purchase.version() != version {
        return Err(purchase_changed());
    }
    let not_waiting = |message| Err(rule("input_purchase_not_waiting", message));
    if purchase.is_undone() || purchase.undone().is_some() {
        return not_waiting("Esta compra foi estornada.");
    }
    if !purchase.awaits_delivery() {
        return not_waiting("Esta compra entrou no estoque quando foi registrada.");
    }
    let deliveries = repositories
        .input_purchases
        .deliveries(company_id, &[id])
        .await?
        .remove(&id)
        .unwrap_or_default();
    Ok((purchase, deliveries))
}

/// Who loses to somebody writing the same purchase at that moment reads what a late one reads.
fn told_as_changed(saved: Result<bool, UseCaseError>) -> Result<(), UseCaseError> {
    match saved {
        Err(UseCaseError::Repository(RepositoryError::Conflict(_))) => Err(purchase_changed()),
        saved => saved.map(|_| ()),
    }
}

pub fn input_purchase_json(purchase: &InputPurchase) -> serde_json::Value {
    json!({
        "id": purchase.id(),
        "company_id": purchase.company_id(),
        "supplier_id": purchase.supplier_id(),
        "invoice_number": purchase.invoice_number(),
        "purchased_on": purchase.purchased_on(),
        "category_id": purchase.category_id(),
        "items": purchase
            .items()
            .iter()
            .map(|item| json!({
                "product_id": item.product_id(),
                "quantity": item.quantity(),
                "cost": item.cost(),
                "package_grams": item.package_grams(),
            }))
            .collect::<Vec<_>>(),
        "status": purchase.status().as_str(),
        "purchase_request_id": purchase.purchase_request_id(),
        "freight_value": purchase.freight_value(),
        "freight_id": purchase.freight_id(),
        "awaits_delivery": purchase.awaits_delivery(),
        "fiscal_note": purchase.fiscal_note().map(|note| json!({
            "invoice_id": note.invoice_id,
            "number": note.number,
        })),
        "created_at": purchase.created_at(),
    })
}

pub fn label_ids<'a>(purchases: impl Iterator<Item = &'a InputPurchase>) -> LabelIds {
    let mut ids = LabelIds::default();
    for purchase in purchases {
        ids.partners.push(purchase.supplier_id());
        ids.categories.push(purchase.category_id());
        ids.purchase_requests.extend(purchase.purchase_request_id());
        ids.recorded_products
            .extend(purchase.items().iter().map(|item| item.product_id()));
        ids.titles.push(TitleOrigin::InputPurchase(purchase.id()));
    }
    ids
}

/// What came of the purchases, asked only for the ones that wait for their delivery, and the ids
/// of their labels, without the bills for who may not read the purchases. Who received, closed or
/// undid, and what they typed, only for a person on the screen who opens them.
pub async fn with_deliveries(
    repositories: &Repositories,
    actor: &Actor,
    purchases: &mut [InputPurchase],
) -> Result<(HashMap<Uuid, Deliveries>, LabelIds), UseCaseError> {
    let waiting: Vec<Uuid> = purchases
        .iter()
        .filter(|purchase| purchase.awaits_delivery())
        .map(InputPurchase::id)
        .collect();
    let mut deliveries = if waiting.is_empty() {
        HashMap::new()
    } else {
        repositories
            .input_purchases
            .deliveries(actor.company_id(), &waiting)
            .await?
    };
    let mut ids = label_ids(purchases.iter());
    if !actor.has("input_purchase:read") {
        ids.titles.clear();
    }
    let opens = actor.has("input_purchase:read") || actor.has("input_receipt:create");
    if opens && actor.user_id().is_some() && actor.caller().assistant_connection_id().is_none() {
        ids.members.extend(
            purchases
                .iter()
                .filter_map(|purchase| purchase.undone()?.by),
        );
        ids.members
            .extend(deliveries.values().flat_map(Deliveries::people));
    } else {
        purchases
            .iter_mut()
            .for_each(InputPurchase::hide_undo_reason);
        deliveries.values_mut().for_each(Deliveries::hide_reasons);
    }
    Ok((deliveries, ids))
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::application::usecases::input_purchase::get::{
        GetInputPurchaseRequest, GetInputPurchaseUseCase,
    };
    use crate::application::usecases::input_purchase::list::{
        ListInputPurchasesRequest, ListInputPurchasesUseCase,
    };
    use crate::enterprise::entities::input_delivery::{
        InputPurchaseClosing, InputReceipt, InputReceiptItem, InputUndo,
    };
    use crate::enterprise::entities::input_purchase::{InputPurchaseItem, InputPurchaseRecord};
    use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;

    const REASON: &str = "Combinado com o fornecedor";

    /// A purchase undone, with a receipt undone and a closing reopened, all by `user`.
    fn seeded(kit: &Kit, user: Uuid) -> Uuid {
        let undo = || InputUndo {
            at: Utc::now(),
            by: Some(user),
            reason: Some(REASON.to_string()),
        };
        let purchase = InputPurchase::restore(InputPurchaseRecord {
            id: Uuid::now_v7(),
            company_id: kit.company_id,
            supplier_id: kit.supplier,
            invoice_number: None,
            purchased_on: date("2026-03-10"),
            category_id: kit.category("Combustível").id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 10, 1_000).unwrap()],
            status: InputPurchaseStatus::Registered,
            purchase_request_id: None,
            freight_value: None,
            freight_id: None,
            awaits_delivery: true,
            undone: Some(undo()),
            version: 0,
            created_at: Utc::now(),
        })
        .unwrap();
        let id = purchase.id();
        let deliveries = Deliveries {
            receipts: vec![InputReceipt {
                id: Uuid::now_v7(),
                received_on: date("2026-03-12"),
                received_by: user,
                created_at: Utc::now(),
                excess_reason: Some(REASON.to_string()),
                items: vec![InputReceiptItem {
                    line: 1,
                    quantity: 11,
                    excess: 1,
                    cost: 1_000,
                }],
                undone: Some(undo()),
            }],
            closings: vec![InputPurchaseClosing {
                id: Uuid::now_v7(),
                line: 1,
                quantity: 10,
                cost: 1_000,
                reason: Some(REASON.to_string()),
                closed_by: user,
                closed_at: Utc::now(),
                reopened: Some(undo()),
            }],
        };
        kit.members.set(kit.company_id, user, "Maria Souza");
        kit.store.seed(|state| {
            state.input_purchases.push(purchase);
            state.input_deliveries.insert(id, deliveries);
        });
        id
    }

    fn reasons(purchase: &InputPurchase, deliveries: &Deliveries) -> Vec<String> {
        let receipt = &deliveries.receipts[0];
        let closing = &deliveries.closings[0];
        [
            purchase.undone().unwrap().reason.clone(),
            receipt.excess_reason.clone(),
            receipt.undone.as_ref().unwrap().reason.clone(),
            closing.reason.clone(),
            closing.reopened.as_ref().unwrap().reason.clone(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// How many reasons the caller reads and whether it reads the name, on the detail and on the
    /// list.
    async fn read(kit: &Kit, actor: &Actor, id: Uuid) -> [(usize, bool); 2] {
        let user = kit.store.state().input_deliveries[&id].receipts[0].received_by;
        let detail = GetInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(actor, GetInputPurchaseRequest { id })
            .await
            .unwrap();
        let list = ListInputPurchasesUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                actor,
                ListInputPurchasesRequest {
                    page: None,
                    per_page: None,
                    supplier_id: None,
                    product_id: None,
                    status: None,
                    from: None,
                    to: None,
                    in_barter: None,
                    pending_delivery: None,
                },
            )
            .await
            .unwrap();
        [
            (
                reasons(&detail.data, &detail.deliveries).len(),
                detail.labels.member(user).is_some(),
            ),
            (
                reasons(&list.data[0], &list.deliveries[&id]).len(),
                list.labels.member(user).is_some(),
            ),
        ]
    }

    #[tokio::test]
    async fn a_person_reads_who_and_why_and_a_key_and_the_assistant_do_not() {
        let kit = Kit::new();
        let id = seeded(&kit, Uuid::now_v7());
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            kit.company_id,
            ["input_purchase:read".to_string()].into(),
        );
        let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());

        let person = kit.member(&["input_purchase:read"]);
        assert_eq!(read(&kit, &person, id).await, [(5, true); 2]);
        assert_eq!(read(&kit, &key, id).await, [(0, false); 2]);
        assert_eq!(read(&kit, &assistant, id).await, [(0, false); 2]);
    }
}
