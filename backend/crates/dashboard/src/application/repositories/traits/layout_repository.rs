use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use crate::enterprise::entities::SavedLayout;
use crate::enterprise::value_objects::{Layout, Scope};

pub(crate) type SaveAudit =
    Box<dyn FnOnce(Option<&SavedLayout>, &SavedLayout) -> ActionPerformed + Send>;

pub(crate) type ResetAudit = Box<dyn FnOnce(&SavedLayout) -> ActionPerformed + Send>;

pub(crate) type CountAudit = Box<dyn FnOnce(u64) -> ActionPerformed + Send>;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Saved {
    Done(SavedLayout),
    Changed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PurgeTarget {
    Member {
        company_id: Uuid,
        user_id: Uuid,
        up_to: DateTime<Utc>,
    },
    User(Uuid),
    Company(Uuid),
}

#[async_trait]
pub(crate) trait LayoutRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        scope: Scope,
    ) -> Result<Option<SavedLayout>, RepositoryError>;
    async fn save(
        &self,
        company_id: Uuid,
        scope: Scope,
        layout: Layout,
        expected_version: Option<i32>,
        now: DateTime<Utc>,
        audit: SaveAudit,
    ) -> Result<Saved, RepositoryError>;
    async fn reset(
        &self,
        company_id: Uuid,
        scope: Scope,
        audit: ResetAudit,
    ) -> Result<Option<SavedLayout>, RepositoryError>;
    async fn purge(
        &self,
        target: PurgeTarget,
        inbox: &InboxEntry,
        audit: CountAudit,
    ) -> Result<Option<u64>, RepositoryError>;
}
