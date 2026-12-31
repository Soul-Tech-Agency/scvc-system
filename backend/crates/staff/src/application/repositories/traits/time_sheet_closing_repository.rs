use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::time_sheet_closing::TimeSheetClosing;
use crate::enterprise::value_objects::month::Month;

#[async_trait]
pub trait TimeSheetClosingRepository: Send + Sync {
    async fn open_of(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
    ) -> Result<Vec<TimeSheetClosing>, RepositoryError>;

    async fn find_open(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        month: Month,
    ) -> Result<Option<TimeSheetClosing>, RepositoryError>;

    async fn register(
        &self,
        closing: &TimeSheetClosing,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(
        &self,
        closing: &TimeSheetClosing,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
