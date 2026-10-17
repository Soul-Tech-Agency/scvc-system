use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::product_catalog::{ProductCatalog, ProductInfo};

#[derive(Default)]
pub struct FakeProductCatalog {
    products: Mutex<Vec<(Uuid, ProductInfo)>>,
}

impl FakeProductCatalog {
    pub fn with(self, company_id: Uuid, id: Uuid, name: &str, category: &str) -> Self {
        self.products.lock().unwrap().push((
            company_id,
            ProductInfo {
                id,
                name: name.to_string(),
                category: category.to_string(),
            },
        ));
        self
    }
}

#[async_trait]
impl ProductCatalog for FakeProductCatalog {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<ProductInfo>, UseCaseError> {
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
