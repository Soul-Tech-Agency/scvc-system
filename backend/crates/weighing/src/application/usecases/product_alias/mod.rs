pub mod get;
pub mod list;
pub mod unlink_product;
pub mod update;

use std::collections::HashMap;

use serde_json::{Value, json};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::{AliasLabels, unique};
use crate::application::ports::product_catalog::{CatalogProduct, ProductCatalog};
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::enterprise::entities::product_alias::ProductAlias;

fn alias_json(alias: &ProductAlias) -> Value {
    json!({
        "id": alias.id(),
        "company_id": alias.company_id(),
        "scale_id": alias.scale_id(),
        "external_id": alias.external_id(),
        "name": alias.name(),
        "product_id": alias.product_id(),
        "no_stock": alias.no_stock(),
        "created_at": alias.created_at(),
    })
}

async fn labels(
    scales: &dyn ScaleRepository,
    products: &dyn ProductCatalog,
    company_id: Uuid,
    aliases: &[&ProductAlias],
) -> Result<AliasLabels, UseCaseError> {
    let product_ids = unique(aliases.iter().filter_map(|alias| alias.product_id()));
    let found: HashMap<Uuid, CatalogProduct> = if product_ids.is_empty() {
        HashMap::new()
    } else {
        products
            .find(company_id, &product_ids)
            .await?
            .into_iter()
            .map(|product| (product.id, product))
            .collect()
    };
    let names = found
        .values()
        .map(|product| (product.id, product.name.clone()))
        .collect();
    Ok(AliasLabels::load(
        scales,
        company_id,
        aliases.iter().map(|alias| alias.scale_id()).collect(),
        names,
    )
    .await?
    .with_products(found))
}
