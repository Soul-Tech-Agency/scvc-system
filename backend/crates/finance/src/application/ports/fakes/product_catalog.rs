use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::product_catalog::{
    ProductCatalog, ProductInfo, RecordedProductInfo,
};

#[derive(Default)]
pub struct FakeProductCatalog {
    products: Mutex<Vec<(Uuid, ProductInfo)>>,
    removed: Mutex<HashSet<Uuid>>,
}

impl FakeProductCatalog {
    pub fn with(self, company_id: Uuid, product: ProductInfo) -> Self {
        self.set(company_id, product);
        self
    }

    pub fn set(&self, company_id: Uuid, product: ProductInfo) {
        self.products.lock().unwrap().push((company_id, product));
    }

    pub fn remove(&self, id: Uuid) {
        self.removed.lock().unwrap().insert(id);
    }

    pub fn purge(&self, id: Uuid) {
        self.products
            .lock()
            .unwrap()
            .retain(|(_, product)| product.id != id);
    }
}

#[async_trait]
impl ProductCatalog for FakeProductCatalog {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<ProductInfo>, UseCaseError> {
        Ok(self
            .find_even_removed(company_id, ids)
            .await?
            .into_iter()
            .filter(|recorded| !recorded.removed)
            .map(|recorded| recorded.product)
            .collect())
    }

    async fn find_even_removed(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<RecordedProductInfo>, UseCaseError> {
        let removed = self.removed.lock().unwrap();
        Ok(self
            .products
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, product)| *company == company_id && ids.contains(&product.id))
            .map(|(_, product)| RecordedProductInfo {
                product: product.clone(),
                removed: removed.contains(&product.id),
            })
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
