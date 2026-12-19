use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::participant_alias::ParticipantAlias;
use crate::enterprise::value_objects::normalized_name::NormalizedName;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParticipantAliasFilter {
    pub scale_id: Option<Uuid>,
    pub partner_type: Option<PartnerType>,
    pub linked: Option<bool>,
    pub partner_id: Option<Uuid>,
    pub search: Option<NormalizedName>,
}

#[async_trait]
pub trait ParticipantAliasRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ParticipantAlias>, RepositoryError>;

    /// The alias only when it belongs to a physical scale: the alias routes
    /// never reach a manual ticket's alias (ADR 0049 D3).
    async fn find_scale_alias(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ParticipantAlias>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<ParticipantAlias>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ParticipantAliasFilter,
        page: &PageRequest,
    ) -> Result<Page<ParticipantAlias>, RepositoryError>;

    async fn save(
        &self,
        alias: &ParticipantAlias,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn count_linked(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<i64, RepositoryError>;

    async fn unlink_partner(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError>;
}
