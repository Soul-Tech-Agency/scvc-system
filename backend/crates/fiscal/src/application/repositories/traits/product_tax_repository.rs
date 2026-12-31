use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::product_tax::ProductTax;
use crate::enterprise::value_objects::ncm::Ncm;

#[async_trait]
pub trait ProductTaxRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        product_id: Uuid,
    ) -> Result<Option<ProductTax>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<ProductTax>, RepositoryError>;

    async fn products_with_ncm(
        &self,
        company_id: Uuid,
        ncm: &Ncm,
    ) -> Result<Vec<Uuid>, RepositoryError>;

    async fn save(&self, tax: &ProductTax, action: &ActionPerformed)
    -> Result<(), RepositoryError>;
}
