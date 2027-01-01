use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::salary_launch_directory::{SalaryLaunchDirectory, SalaryToLaunch};

#[derive(Default)]
pub struct FakeSalaryLaunchDirectory {
    months: Mutex<HashSet<(Uuid, Uuid, NaiveDate)>>,
    salaries: Mutex<HashMap<(Uuid, Uuid, NaiveDate), SalaryToLaunch>>,
}

impl FakeSalaryLaunchDirectory {
    pub fn set(&self, company_id: Uuid, partner_id: Uuid, month: NaiveDate) {
        self.months
            .lock()
            .unwrap()
            .insert((company_id, partner_id, month));
    }

    pub fn set_salary(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        month: NaiveDate,
        salary: SalaryToLaunch,
    ) {
        self.salaries
            .lock()
            .unwrap()
            .insert((company_id, partner_id, month), salary);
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

    async fn salary_to_launch(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        month: NaiveDate,
    ) -> Result<Option<SalaryToLaunch>, UseCaseError> {
        Ok(self
            .salaries
            .lock()
            .unwrap()
            .get(&(company_id, partner_id, month))
            .copied())
    }
}
