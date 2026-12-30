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

    /// With `expected`, what each allocation takes the place of must still be that division
    /// (`Some(None)`: none), or it is a conflict on `allocations_key`: for a default, the default
    /// in effect in its month; for a month, the division in effect in it.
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
