use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{LateCheck, RegisterOutcome};
use crate::enterprise::entities::{ChangeRecord, PurgedSubject};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ChangeRecordFilter {
    pub(crate) from: Option<DateTime<Utc>>,
    pub(crate) to: Option<DateTime<Utc>>,
    pub(crate) actor_id: Option<Uuid>,
    pub(crate) action: Option<String>,
    pub(crate) entity: Option<String>,
    pub(crate) entity_id: Option<Uuid>,
    pub(crate) request_id: Option<Uuid>,
}

#[async_trait]
pub(crate) trait ChangeRecordRepository: Send + Sync {
    async fn register(
        &self,
        record: &ChangeRecord,
        check: LateCheck<'_>,
    ) -> Result<RegisterOutcome, RepositoryError>;

    async fn find(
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

    async fn anonymizable(
        &self,
        subject_id: Uuid,
        limit: i64,
    ) -> Result<Vec<ChangeRecord>, RepositoryError>;

    async fn save_anonymized(
        &self,
        subject: &PurgedSubject,
        records: &[ChangeRecord],
    ) -> Result<u64, RepositoryError>;
}
