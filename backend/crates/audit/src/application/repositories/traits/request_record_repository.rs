use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::request_record::RequestRecord;
use crate::enterprise::value_objects::period::Period;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RequestRecordFilter {
    pub period: Period,
    pub actor_id: Option<Uuid>,
    pub route: Option<String>,
    pub method: Option<String>,
    pub status: Option<i16>,
    pub assistant_connection_id: Option<Uuid>,
    /// Leaves out the records of finance documents, for an assistant caller.
    pub without_documents: bool,
}

#[async_trait]
pub trait RequestRecordRepository: Send + Sync {
    async fn register(
        &self,
        record: RequestRecord,
        at: DateTime<Utc>,
        inbox: &InboxEntry,
    ) -> Result<Option<RequestRecord>, RepositoryError>;

    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<RequestRecord>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &RequestRecordFilter,
        page: &PageRequest,
    ) -> Result<Page<RequestRecord>, RepositoryError>;
}
