pub(crate) mod get;
pub(crate) mod list;
pub(crate) mod purge;
pub(crate) mod register;
pub(crate) mod remove;
pub(crate) mod update;

use serde_json::{Value, json};

use crate::enterprise::entities::Product;

fn snapshot(product: &Product) -> Value {
    json!({
        "id": product.id(),
        "name": product.name(),
        "category": product.category().as_str(),
        "subcategory": product.category().subcategory(),
        "unit": product.unit().as_str(),
        "created_at": product.created_at(),
        "deleted_at": product.deleted_at(),
    })
}
