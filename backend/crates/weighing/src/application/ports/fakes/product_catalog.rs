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

    async fn search_ids(
        &self,
        company_id: Uuid,
        term: &str,
        limit: u32,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let term = term.to_lowercase();
        let mut found: Vec<(String, Uuid)> = self
            .products
            .iter()
            .filter(|(company, product)| {
                *company == company_id && product.name.to_lowercase().contains(&term)
            })
            .map(|(_, product)| (product.name.to_lowercase(), product.id))
            .collect();
        found.sort();
        Ok(found
            .into_iter()
            .take(limit as usize)
            .map(|(_, id)| id)
            .collect())
    }
}
