pub mod get;
pub mod list;
pub mod update;

use std::collections::HashMap;

use serde_json::{Value, json};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::product_catalog::{ProductCatalog, ProductInfo};
use crate::application::usecases::unique;
use crate::enterprise::entities::product_tax::ProductTax;

fn product_tax_json(tax: &ProductTax) -> Value {
    json!({
        "product_id": tax.product_id(),
        "company_id": tax.company_id(),
        "ncm": tax.ncm().as_str(),
        "unit": tax.unit().as_str(),
    })
}

async fn products(
    catalog: &dyn ProductCatalog,
    company_id: Uuid,
    ids: Vec<Uuid>,
) -> Result<HashMap<Uuid, ProductInfo>, UseCaseError> {
    let ids = unique(ids);
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(catalog
        .find(company_id, &ids)
        .await?
        .into_iter()
        .map(|product| (product.id, product))
        .collect())
}
