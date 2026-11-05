use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::run::{Run, RunVersion};
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::RunType;

pub const RUN_EXISTS: &str = "runs_key";
pub const RUN_CHANGED: &str = "run_versions_number_key";

#[async_trait]
pub trait RunRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Run>, RepositoryError>;

    async fn find_by_key(
        &self,
        company_id: Uuid,
        competence: Competence,
        run_type: RunType,
        label: Option<&str>,
    ) -> Result<Option<Run>, RepositoryError>;

    async fn versions(
        &self,
        company_id: Uuid,
        run_id: Uuid,
    ) -> Result<Vec<RunVersion>, RepositoryError>;

    async fn record(
        &self,
        run: &Run,
        version: &RunVersion,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn add_version(
        &self,
        version: &RunVersion,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
