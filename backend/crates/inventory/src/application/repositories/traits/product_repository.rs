use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::Outcome;
use crate::enterprise::entities::Product;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ProductFilter {
    pub(crate) category: Option<String>,
    pub(crate) subcategory: Option<String>,
    pub(crate) search: Option<String>,
    pub(crate) ids: Option<Vec<Uuid>>,
}

#[async_trait]
pub(crate) trait ProductRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Product>, RepositoryError>;
    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Product>, RepositoryError>;
    async fn exists_name(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;
    async fn list(
        &self,
        company_id: Uuid,
        filter: &ProductFilter,
        page: &PageRequest,
    ) -> Result<Page<Product>, RepositoryError>;
    async fn register(
        &self,
        product: &Product,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn update(
        &self,
        product: &Product,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn remove(
        &self,
        product: &Product,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn purge(
        &self,
        product: &Product,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<Outcome<()>, RepositoryError>;
}
