pub mod get;
pub mod report;
pub mod update;

use std::collections::HashMap;

use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::enterprise::entities::product::Product;
use crate::enterprise::entities::residue_setting::ResidueSetting;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResidueSettingView {
    pub grain: Product,
    pub residue: Option<Product>,
}

async fn views(
    products: &dyn ProductRepository,
    company_id: Uuid,
    settings: &[ResidueSetting],
) -> Result<Vec<ResidueSettingView>, UseCaseError> {
    let mut ids: Vec<Uuid> = settings
        .iter()
        .flat_map(|setting| {
            [
                Some(setting.grain_product_id()),
                setting.residue_product_id(),
            ]
        })
        .flatten()
        .collect();
    ids.sort();
    ids.dedup();
    let found: HashMap<Uuid, Product> = if ids.is_empty() {
        HashMap::new()
    } else {
        products
            .find_many(company_id, &ids)
            .await?
            .into_iter()
            .map(|product| (product.id(), product))
            .collect()
    };
    let mut views: Vec<ResidueSettingView> = settings
        .iter()
        .filter_map(|setting| {
            let grain = found
                .get(&setting.grain_product_id())
                .filter(|grain| grain.deleted_at().is_none())?;
            Some(ResidueSettingView {
                grain: grain.clone(),
                residue: setting
                    .residue_product_id()
                    .and_then(|id| found.get(&id))
                    .cloned(),
            })
        })
        .collect();
    views.sort_by(|a, b| (a.grain.name(), a.grain.id()).cmp(&(b.grain.name(), b.grain.id())));
    Ok(views)
}
