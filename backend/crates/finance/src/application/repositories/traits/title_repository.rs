use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{Outcome, TitleChange};
use crate::enterprise::entities::Title;
use crate::enterprise::value_objects::{TitleKind, TitleOrigin, TitleStatusFilter};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct TitleFilter {
    pub(crate) kind: Option<TitleKind>,
    pub(crate) partner_id: Option<Uuid>,
    pub(crate) category_id: Option<Uuid>,
    pub(crate) status: Option<TitleStatusFilter>,
    pub(crate) due_from: Option<NaiveDate>,
    pub(crate) due_to: Option<NaiveDate>,
    pub(crate) origin: Option<&'static str>,
    pub(crate) origin_id: Option<Uuid>,
}

#[async_trait]
pub(crate) trait TitleRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Title>, RepositoryError>;
    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Title>, RepositoryError>;
    async fn find_by_origin(
        &self,
        company_id: Uuid,
        origin: TitleOrigin,
    ) -> Result<Option<Title>, RepositoryError>;
    async fn list(
        &self,
        company_id: Uuid,
        filter: &TitleFilter,
        today: NaiveDate,
        page: &PageRequest,
    ) -> Result<Page<Title>, RepositoryError>;
    async fn save(
        &self,
        change: &TitleChange,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn purge(
        &self,
        title: &Title,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
}
