use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};

use crate::enterprise::value_objects::purged_subject::PurgedSubject;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AnonymizedCounts {
    pub request_records: i64,
    pub change_records: i64,
}

pub type AnonymizationAction<'a> =
    dyn Fn(&PurgedSubject, &AnonymizedCounts) -> ActionPerformed + Send + Sync + 'a;

#[async_trait]
pub trait PurgedSubjectRepository: Send + Sync {
    async fn anonymize(
        &self,
        subject: &PurgedSubject,
        at: DateTime<Utc>,
        action: &AnonymizationAction<'_>,
        inbox: &InboxEntry,
    ) -> Result<Option<AnonymizedCounts>, RepositoryError>;
}
