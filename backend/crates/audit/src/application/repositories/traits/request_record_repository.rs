use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{LateCheck, RegisterOutcome};
use crate::enterprise::entities::{PurgedSubject, RequestRecord};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RequestRecordFilter {
    pub(crate) from: Option<DateTime<Utc>>,
    pub(crate) to: Option<DateTime<Utc>>,
    pub(crate) actor_id: Option<Uuid>,
    pub(crate) route: Option<String>,
    pub(crate) method: Option<String>,
    pub(crate) status: Option<i16>,
    pub(crate) request_id: Option<Uuid>,
}

#[async_trait]
pub(crate) trait RequestRecordRepository: Send + Sync {
    async fn register(
        &self,
        record: &RequestRecord,
        check: LateCheck<'_>,
    ) -> Result<RegisterOutcome, RepositoryError>;

    async fn find(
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

    async fn anonymizable(
        &self,
        subject_id: Uuid,
        limit: i64,
    ) -> Result<Vec<RequestRecord>, RepositoryError>;

    async fn save_anonymized(
        &self,
        subject: &PurgedSubject,
        records: &[RequestRecord],
    ) -> Result<u64, RepositoryError>;

    async fn sign_in_requests(
        &self,
        user_id: Uuid,
        limit: i64,
    ) -> Result<Vec<RequestRecord>, RepositoryError>;

    async fn save_cleared(&self, records: &[RequestRecord]) -> Result<u64, RepositoryError>;

    async fn truncate_anonymized_at(&self, limit: i64) -> Result<u64, RepositoryError>;
}
