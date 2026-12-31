use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompanyDataCounts {
    pub areas: i64,
    pub sectors: i64,
    pub tasks: i64,
    pub observations: i64,
    pub attachments: i64,
    pub steps: i64,
    pub comments: i64,
    pub task_events: i64,
    pub files: i64,
    pub routines: i64,
    pub routine_runs: i64,
    pub write_idempotency: i64,
}

impl CompanyDataCounts {
    pub fn is_empty(&self) -> bool {
        self.areas == 0
            && self.sectors == 0
            && self.tasks == 0
            && self.observations == 0
            && self.attachments == 0
            && self.steps == 0
            && self.comments == 0
            && self.task_events == 0
            && self.files == 0
            && self.routines == 0
            && self.routine_runs == 0
            && self.write_idempotency == 0
    }
}

#[async_trait]
pub trait CompanyDataRepository: Send + Sync {
    async fn count(&self, company_id: Uuid) -> Result<CompanyDataCounts, RepositoryError>;

    async fn purge(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError>;
}
