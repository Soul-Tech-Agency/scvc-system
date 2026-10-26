use std::sync::Mutex;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::finance_directory::{FinanceDirectory, PlantingExpense};

#[derive(Default)]
pub struct FakeFinanceDirectory {
    expenses: Mutex<Vec<(Uuid, PlantingExpense)>>,
}

impl FakeFinanceDirectory {
    pub fn add(&self, company_id: Uuid, planting_id: Uuid, amount: i64) {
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
}
