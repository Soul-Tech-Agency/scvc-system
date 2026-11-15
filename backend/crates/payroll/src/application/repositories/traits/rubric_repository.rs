use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::rubric::Rubric;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RubricUsage {
    pub rubric: Rubric,
    pub usage_count: i64,
}

#[async_trait]
pub trait RubricRepository: Send + Sync {
    async fn list(&self, company_id: Uuid) -> Result<Vec<RubricUsage>, RepositoryError>;

    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Rubric>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Rubric>, RepositoryError>;

    async fn register(
        &self,
        rubric: &Rubric,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(&self, rubric: &Rubric, action: &ActionPerformed) -> Result<(), RepositoryError>;
}
