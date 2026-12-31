use std::sync::Mutex;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::finance_directory::{FinanceDirectory, PlantingExpense};

#[derive(Default)]
pub struct FakeFinanceDirectory {
    expenses: Mutex<Vec<(Uuid, PlantingExpense)>>,
    general: Mutex<Vec<(Uuid, NaiveDate, i64)>>,
}

impl FakeFinanceDirectory {
    pub fn add(&self, company_id: Uuid, planting_id: Uuid, amount: i64) {
        self.push(company_id, planting_id, (amount, 0), false);
    }

    pub fn add_with_interest(
        &self,
        company_id: Uuid,
        planting_id: Uuid,
        amount: i64,
        interest: i64,
    ) {
        self.push(company_id, planting_id, (amount, interest), false);
    }

    pub fn add_payroll(&self, company_id: Uuid, planting_id: Uuid, amount: i64, interest: i64) {
        self.push(company_id, planting_id, (amount, interest), true);
    }

    pub fn add_general(&self, company_id: Uuid, date: &str, amount: i64) {
        self.general
            .lock()
            .unwrap()
            .push((company_id, date.parse().unwrap(), amount));
    }

    fn push(
        &self,
        company_id: Uuid,
        planting_id: Uuid,
        (amount, interest): (i64, i64),
        payroll: bool,
    ) {
        self.expenses.lock().unwrap().push((
            company_id,
            PlantingExpense {
                planting_id,
                kind: "payable".to_string(),
                id: Uuid::now_v7(),
                description: "Pulverização aérea".to_string(),
                category_name: None,
                date: NaiveDate::from_ymd_opt(2025, 11, 10).unwrap(),
                amount,
                interest,
                payroll,
            },
        ));
    }
}

#[async_trait]
impl FinanceDirectory for FakeFinanceDirectory {
    async fn planting_expenses(
        &self,
        company_id: Uuid,
        planting_ids: &[Uuid],
    ) -> Result<Vec<PlantingExpense>, UseCaseError> {
        Ok(self
            .expenses
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, expense)| {
                *company == company_id && planting_ids.contains(&expense.planting_id)
            })
            .map(|(_, expense)| expense.clone())
            .collect())
    }

    async fn general_expenses(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<i64, UseCaseError> {
        Ok(self
            .general
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, date, _)| *company == company_id && (from..=to).contains(date))
            .map(|(_, _, amount)| amount)
            .sum())
    }
}
