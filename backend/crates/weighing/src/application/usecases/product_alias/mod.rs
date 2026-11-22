pub(crate) mod get;
pub(crate) mod list;
pub(crate) mod unlink_product;
pub(crate) mod update;

use serde_json::{Value, json};

use crate::enterprise::entities::ProductAlias;

pub(crate) fn snapshot(alias: &ProductAlias) -> Value {
    json!({
        "scale_id": alias.scale_id(),
        "external_id": alias.external_id(),
        "name": alias.name(),
        "product_id": alias.product_id(),
    })
}
