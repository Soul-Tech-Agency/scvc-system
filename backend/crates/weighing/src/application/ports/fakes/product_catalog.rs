use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::product_catalog::{CatalogProduct, ProductCatalog};

#[derive(Default)]
pub struct FakeProductCatalog {
    products: Vec<(Uuid, CatalogProduct)>,
}

impl FakeProductCatalog {
    pub fn with(mut self, company_id: Uuid, product: CatalogProduct) -> Self {
        self.products.push((company_id, product));
        self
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
            .iter()
            .filter(|(company, product)| *company == company_id && ids.contains(&product.id))
            .map(|(_, product)| product.clone())
            .collect())
    }
}
