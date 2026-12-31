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
    pub fn with(self, company_id: Uuid, product: ProductInfo) -> Self {
        self.set(company_id, product);
        self
    }

    pub fn set(&self, company_id: Uuid, product: ProductInfo) {
        self.products.lock().unwrap().push((company_id, product));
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

    async fn grains_of_crop(
        &self,
        company_id: Uuid,
        crop: &str,
    ) -> Result<Vec<ProductInfo>, UseCaseError> {
        Ok(self
            .products
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, product)| {
                *company == company_id
                    && product.is_grain()
                    && product.subcategory.as_deref() == Some(crop)
            })
            .map(|(_, product)| product.clone())
            .collect())
    }
}
