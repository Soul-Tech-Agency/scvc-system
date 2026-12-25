use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::middleware::former_employee_partner_ids;

/// `party::EmployeeHistory` over `staff` and `finance`: the partners with any employee record or
/// any employee payment.
pub struct PartyEmployeeHistory {
    pool: PgPool,
}

impl PartyEmployeeHistory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl party::EmployeeHistory for PartyEmployeeHistory {
    async fn partner_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(former_employee_partner_ids(&self.pool, company_id).await?)
    }
}
