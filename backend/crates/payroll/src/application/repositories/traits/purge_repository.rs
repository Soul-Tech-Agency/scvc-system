use std::collections::BTreeMap;

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

pub type PurgeCounts = BTreeMap<&'static str, u64>;

#[async_trait]
pub trait PurgeRepository: Send + Sync {
    async fn purge(
        &self,
        company_id: Uuid,
        inbox: Option<InboxEntry>,
        action: &(dyn for<'x> Fn(&'x PurgeCounts) -> ActionPerformed + Send + Sync),
    ) -> Result<Option<PurgeCounts>, RepositoryError>;
}
