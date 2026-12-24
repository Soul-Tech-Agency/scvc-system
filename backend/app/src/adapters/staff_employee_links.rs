use async_trait::async_trait;
use chrono::Utc;
use chrono_tz::America::Sao_Paulo;
use party::EmployeeDirectory;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

/// `party`'s view of the accounts linked to employees, built on `staff::is_employee_linked`.
pub struct StaffEmployeeLinks {
    pool: PgPool,
}

impl StaffEmployeeLinks {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl EmployeeDirectory for StaffEmployeeLinks {
    async fn is_linked(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        user_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        let today = Utc::now().with_timezone(&Sao_Paulo).date_naive();
        Ok(staff::is_employee_linked(&self.pool, company_id, employee_id, user_id, today).await?)
    }
}
