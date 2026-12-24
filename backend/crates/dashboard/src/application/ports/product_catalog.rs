use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::evaluation_sources::SourceCall;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProductMeasure {
    Kilogram,
    Liter,
    Unit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Product {
    pub id: Uuid,
    pub name: String,
    pub crop: Option<String>,
    pub measure: ProductMeasure,
}

#[async_trait]
pub trait ProductCatalog: Send {
    async fn products(
        &mut self,
        call: SourceCall,
        ids: &[Uuid],
    ) -> Result<Vec<Product>, UseCaseError>;

    async fn grain_products(&mut self, call: SourceCall) -> Result<Vec<Product>, UseCaseError>;
}
