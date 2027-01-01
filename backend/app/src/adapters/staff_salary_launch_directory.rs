use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct StaffSalaryLaunchDirectory {
    pool: PgPool,
}

impl StaffSalaryLaunchDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl finance::SalaryLaunchDirectory for StaffSalaryLaunchDirectory {
    async fn will_launch(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        month: NaiveDate,
    ) -> Result<bool, UseCaseError> {
        Ok(staff::will_launch_salary(&self.pool, company_id, partner_id, month).await?)
    }

    async fn salary_to_launch(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        month: NaiveDate,
    ) -> Result<Option<finance::SalaryToLaunch>, UseCaseError> {
        let salary = staff::salary_to_launch(&self.pool, company_id, partner_id, month).await?;
        Ok(salary.map(|salary| finance::SalaryToLaunch {
            amount: salary.amount,
            due_on: salary.due_on,
            category_id: salary.category_id,
        }))
    }
}
