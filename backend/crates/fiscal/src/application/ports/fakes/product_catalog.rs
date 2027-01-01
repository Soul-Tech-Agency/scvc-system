use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::product_catalog::{ProductCatalog, ProductInfo};

#[derive(Default)]
pub struct FakeProductCatalog {
    products: Vec<(Uuid, ProductInfo)>,
}

impl FakeProductCatalog {
    pub fn with(self, company_id: Uuid, id: Uuid, name: &str) -> Self {
        self.with_category(company_id, id, name, "grain")
    }

    pub fn with_category(self, company_id: Uuid, id: Uuid, name: &str, category: &str) -> Self {
        let product = ProductInfo {
            id,
            name: name.to_string(),
            category: category.to_string(),
            subcategory: Some("corn".to_string()),
            unit: "kilogram".to_string(),
        };
        self.with_product(company_id, product)
    }

    pub fn with_product(mut self, company_id: Uuid, product: ProductInfo) -> Self {
        self.products.push((company_id, product));
        self
    }
}

#[async_trait]
impl ProductCatalog for FakeProductCatalog {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<ProductInfo>, UseCaseError> {
        Ok(self
            .products
            .iter()
            .filter(|(company, product)| *company == company_id && ids.contains(&product.id))
            .map(|(_, product)| product.clone())
            .collect())
    }
}
