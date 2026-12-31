use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[async_trait]
pub trait EmployeeDirectory: Send + Sync {
    /// Whether the employee of the company is linked to this account now: not removed, and not
    /// past the last day of work.
    async fn is_linked(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        user_id: Uuid,
    ) -> Result<bool, UseCaseError>;
}
