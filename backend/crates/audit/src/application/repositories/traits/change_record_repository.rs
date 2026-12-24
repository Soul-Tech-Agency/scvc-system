use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::change_record::ChangeRecord;
use crate::enterprise::value_objects::period::Period;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChangeRecordFilter {
    pub period: Period,
    pub actor_id: Option<Uuid>,
    pub action: Option<String>,
    pub entity: Option<String>,
    pub entity_id: Option<Uuid>,
    pub request_id: Option<Uuid>,
    pub assistant_connection_id: Option<Uuid>,
    /// Leaves out the records of finance documents, for an assistant caller.
    pub without_documents: bool,
}

#[async_trait]
pub trait ChangeRecordRepository: Send + Sync {
    async fn register(
        &self,
        record: ChangeRecord,
        at: DateTime<Utc>,
        inbox: &InboxEntry,
    ) -> Result<Option<ChangeRecord>, RepositoryError>;

    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ChangeRecord>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ChangeRecordFilter,
        page: &PageRequest,
    ) -> Result<Page<ChangeRecord>, RepositoryError>;
}
