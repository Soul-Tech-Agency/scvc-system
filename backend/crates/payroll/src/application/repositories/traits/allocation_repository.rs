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

    /// With `expected`, each employee's recorded division in effect in the allocation's month must
    /// still be that one (`Some(None)`: none), or it is a conflict on `allocations_key`.
    async fn set(
        &self,
        allocations: &[Allocation],
        expected: Option<Option<Uuid>>,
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
