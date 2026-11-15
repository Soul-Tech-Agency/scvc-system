use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::allocation::Allocation;
use crate::enterprise::value_objects::competence::Competence;

#[async_trait]
pub trait AllocationRepository: Send + Sync {
    async fn list(
        &self,
        company_id: Uuid,
        employee_ids: Option<&[Uuid]>,
    ) -> Result<Vec<Allocation>, RepositoryError>;

    async fn set(
        &self,
        allocations: &[Allocation],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn clear_month(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        competence: Competence,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError>;
}
