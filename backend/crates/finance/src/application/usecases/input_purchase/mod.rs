pub mod alike;
pub mod get;
pub mod list;
pub mod register;

use serde_json::json;

use crate::application::usecases::LabelIds;
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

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
        "created_at": purchase.created_at(),
    })
}

pub fn label_ids<'a>(purchases: impl Iterator<Item = &'a InputPurchase>) -> LabelIds {
    let mut ids = LabelIds::default();
    for purchase in purchases {
        ids.partners.push(purchase.supplier_id());
        ids.categories.push(purchase.category_id());
        ids.purchase_requests.extend(purchase.purchase_request_id());
        ids.products
            .extend(purchase.items().iter().map(|item| item.product_id()));
        ids.titles.push(TitleOrigin::InputPurchase(purchase.id()));
    }
    ids
}
