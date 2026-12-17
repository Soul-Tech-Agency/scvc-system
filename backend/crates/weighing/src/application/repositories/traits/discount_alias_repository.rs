use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{DomainError, Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::discount_alias::DiscountAlias;
use crate::enterprise::value_objects::normalized_name::NormalizedName;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiscountAliasFilter {
    pub scale_id: Option<Uuid>,
    pub search: Option<NormalizedName>,
    pub moisture: Option<bool>,
}

/// Applies a change to the code as it is now; `None` when nothing changes.
pub type ApplyAlias<'a> = dyn Fn(&DiscountAlias) -> Result<Option<(DiscountAlias, ActionPerformed)>, DomainError>
    + Send
    + Sync
    + 'a;

#[async_trait]
pub trait DiscountAliasRepository: Send + Sync {
    /// The alias only when it belongs to a physical scale: the alias routes
    /// never reach a manual ticket's alias (ADR 0049 D3).
    async fn find_scale_alias(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<DiscountAlias>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<DiscountAlias>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &DiscountAliasFilter,
        page: &PageRequest,
    ) -> Result<Page<DiscountAlias>, RepositoryError>;

    /// Holds the code's row (of a physical scale), applies the change to it
    /// as it is now, and saves it; `None` when there is no such code.
    async fn update(
        &self,
        company_id: Uuid,
        id: Uuid,
        apply: &ApplyAlias<'_>,
    ) -> Result<Option<DiscountAlias>, RepositoryError>;
}
