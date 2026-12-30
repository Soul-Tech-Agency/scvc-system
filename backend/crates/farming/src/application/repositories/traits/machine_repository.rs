use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::machine::Machine;

#[derive(Debug, Clone, Default)]
pub struct MachineFilter {
    /// Part of the name or of the plate or serial number.
    pub search: Option<String>,
    pub active: Option<bool>,
}

#[async_trait]
pub trait MachineRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Machine>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Machine>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &MachineFilter,
        page: &PageRequest,
    ) -> Result<Page<Machine>, RepositoryError>;

    /// Without regard to case, and an inactive machine keeps its name.
    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;

    async fn register(
        &self,
        machine: &Machine,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(
        &self,
        machine: &Machine,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
