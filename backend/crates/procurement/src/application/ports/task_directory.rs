use std::collections::HashSet;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskSummary {
    pub id: Uuid,
    pub number: i64,
    pub title: String,
}

#[async_trait]
pub trait TaskDirectory: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        task_ids: &[Uuid],
    ) -> Result<Vec<TaskSummary>, UseCaseError>;

    async fn responsible_for(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        task_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, UseCaseError>;
}
