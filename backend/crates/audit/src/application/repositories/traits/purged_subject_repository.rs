use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use crate::enterprise::entities::PurgedSubject;
use crate::enterprise::value_objects::SubjectKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GroupedSubject {
    pub(crate) subject_hash: String,
    pub(crate) kind: SubjectKind,
    pub(crate) replacement_id: Uuid,
    pub(crate) purged_at: DateTime<Utc>,
}

#[async_trait]
pub(crate) trait PurgedSubjectRepository: Send + Sync {
    async fn find(&self, ids: &[Uuid]) -> Result<Vec<PurgedSubject>, RepositoryError>;

    async fn record(&self, subject: &PurgedSubject) -> Result<PurgedSubject, RepositoryError>;

    async fn processed(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError>;

    async fn finish(
        &self,
        inbox: &InboxEntry,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError>;

    async fn grouped(
        &self,
        after: Option<&GroupedSubject>,
        limit: i64,
    ) -> Result<Vec<GroupedSubject>, RepositoryError>;

    async fn ungroup(
        &self,
        subject: &GroupedSubject,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError>;

    async fn record_action(&self, action: &ActionPerformed) -> Result<(), RepositoryError>;
}
