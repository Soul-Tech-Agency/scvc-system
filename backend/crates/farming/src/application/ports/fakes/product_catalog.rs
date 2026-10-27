use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::product_catalog::{CatalogProduct, ProductCatalog};

#[derive(Default)]
pub struct FakeProductCatalog {
    products: Mutex<Vec<(Uuid, CatalogProduct)>>,
}

impl FakeProductCatalog {
    pub fn add(&self, company_id: Uuid, name: &str, category: &str, unit: &str) -> CatalogProduct {
        let product = CatalogProduct {
            id: Uuid::now_v7(),
            name: name.to_string(),
            category: category.to_string(),
            subcategory: None,
            unit: unit.to_string(),
        };
        self.products
            .lock()
            .unwrap()
            .push((company_id, product.clone()));
        product
    }
}

#[async_trait]
impl ProductCatalog for FakeProductCatalog {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<CatalogProduct>, UseCaseError> {
        Ok(self
            .products
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, product)| *company == company_id && ids.contains(&product.id))
            .map(|(_, product)| product.clone())
            .collect())
    }
}
