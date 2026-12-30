use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::product_alias::ProductAlias;
use crate::enterprise::value_objects::normalized_name::NormalizedName;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProductAliasFilter {
    pub scale_id: Option<Uuid>,
    pub linked: Option<bool>,
    pub product_id: Option<Uuid>,
    pub no_stock: Option<bool>,
    pub search: Option<NormalizedName>,
}

#[async_trait]
pub trait ProductAliasRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ProductAlias>, RepositoryError>;

    /// The alias only when it belongs to a physical scale: the alias routes
    /// never reach a manual ticket's alias (ADR 0049 D3).
    async fn find_scale_alias(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ProductAlias>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<ProductAlias>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ProductAliasFilter,
        page: &PageRequest,
    ) -> Result<Page<ProductAlias>, RepositoryError>;

    async fn save(
        &self,
        alias: &ProductAlias,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn count_linked(
        &self,
        company_id: Uuid,
        product_id: Uuid,
    ) -> Result<i64, RepositoryError>;

    /// Every product the company's codes are linked to, manual tickets' ones included, once each.
    async fn linked_product_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, RepositoryError>;

    async fn unlink_product(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError>;
}
