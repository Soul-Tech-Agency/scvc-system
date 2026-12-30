use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::employee_directory::EmployeeDirectory;

/// Answers the same for every employee.
pub struct FakeEmployeeDirectory(pub bool);

#[async_trait]
impl EmployeeDirectory for FakeEmployeeDirectory {
    async fn is_linked(&self, _: Uuid, _: Uuid, _: Uuid) -> Result<bool, UseCaseError> {
        Ok(self.0)
    }
}
