use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::salary_launch_directory::SalaryLaunchDirectory;

#[derive(Default)]
pub struct FakeSalaryLaunchDirectory {
    months: Mutex<HashSet<(Uuid, Uuid, NaiveDate)>>,
}

impl FakeSalaryLaunchDirectory {
    pub fn set(&self, company_id: Uuid, partner_id: Uuid, month: NaiveDate) {
        self.months
            .lock()
            .unwrap()
            .insert((company_id, partner_id, month));
    }
}

#[async_trait]
impl SalaryLaunchDirectory for FakeSalaryLaunchDirectory {
    async fn will_launch(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        month: NaiveDate,
    ) -> Result<bool, UseCaseError> {
        Ok(self
            .months
            .lock()
            .unwrap()
            .contains(&(company_id, partner_id, month)))
    }
}
