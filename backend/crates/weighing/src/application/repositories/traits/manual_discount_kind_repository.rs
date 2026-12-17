use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{DomainError, Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::discount_alias::DiscountAlias;
use crate::enterprise::entities::scale::Scale;
use crate::enterprise::value_objects::normalized_name::NormalizedName;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManualDiscountKindFilter {
    pub search: Option<NormalizedName>,
    pub moisture: Option<bool>,
}

/// A discount kind of manual tickets (a discount alias of the company's
/// manual scale, ADR 0049 D6) and whether any ticket uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualDiscountKindView {
    pub kind: DiscountAlias,
    pub in_use: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KindWrite {
    Saved(DiscountAlias),
    NameInUse,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KindUpdate {
    Saved(DiscountAlias),
    Unchanged(DiscountAlias),
    NameInUse,
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KindRemoval {
    Removed(DiscountAlias),
    InUse,
    NotFound,
}

/// Builds the removal's audit record from the kind as it is now.
pub type AuditRemoval<'a> = dyn Fn(&DiscountAlias) -> ActionPerformed + Send + Sync + 'a;

pub type BuildKind<'a> =
    dyn Fn(&Scale) -> Result<(DiscountAlias, ActionPerformed), DomainError> + Send + Sync + 'a;

/// Applies a change to the kind as it is now; `None` when nothing changes.
pub type ApplyKind<'a> = dyn Fn(&DiscountAlias) -> Result<Option<(DiscountAlias, ActionPerformed)>, DomainError>
    + Send
    + Sync
    + 'a;

#[async_trait]
pub trait ManualDiscountKindRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ManualDiscountKindView>, RepositoryError>;

    /// Ordered by `normalized_name, id`.
    async fn list(
        &self,
        company_id: Uuid,
        filter: &ManualDiscountKindFilter,
        page: &PageRequest,
    ) -> Result<Page<ManualDiscountKindView>, RepositoryError>;

    /// Creates the manual scale when missing, holds it, and saves the kind
    /// unless another kind of the company has its `normalized_name`.
    async fn register(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        build: &BuildKind<'_>,
    ) -> Result<KindWrite, RepositoryError>;

    /// Holds the manual scale, then the kind's row, applies the change to
    /// that row, and saves it unless another kind of the company has the new
    /// `normalized_name`.
    async fn update(
        &self,
        company_id: Uuid,
        id: Uuid,
        apply: &ApplyKind<'_>,
    ) -> Result<KindUpdate, RepositoryError>;

    /// Holds the manual scale, then the kind's row, and deletes the kind
    /// when no ticket uses it, recording the audit built from that row.
    async fn remove(
        &self,
        company_id: Uuid,
        id: Uuid,
        audit: &AuditRemoval<'_>,
    ) -> Result<KindRemoval, RepositoryError>;
}
