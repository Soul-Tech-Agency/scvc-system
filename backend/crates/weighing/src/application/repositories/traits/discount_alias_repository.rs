use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::discount_alias::DiscountAlias;
use crate::enterprise::value_objects::normalized_name::NormalizedName;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiscountAliasFilter {
    pub scale_id: Option<Uuid>,
    pub search: Option<NormalizedName>,
    pub moisture: Option<bool>,
    pub impurity: Option<bool>,
}

/// The tickets already received that a mark of moisture would change, and how many of them would
/// then have two moistures, which bills no drying.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReceivedTickets {
    pub tickets: i64,
    pub with_two_moistures: i64,
}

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

    async fn received_tickets(
        &self,
        company_id: Uuid,
        id: Uuid,
        moisture: bool,
    ) -> Result<ReceivedTickets, RepositoryError>;

    /// The moisture mark counts for the tickets received from now on and, with `received`, for the
    /// ones already received too. `received` is what the person saw of them: when either number
    /// isn't that any more, nothing is written and the answer is what would change now.
    async fn save(
        &self,
        alias: &DiscountAlias,
        action: &ActionPerformed,
        received: Option<ReceivedTickets>,
    ) -> Result<Option<ReceivedTickets>, RepositoryError>;
}
