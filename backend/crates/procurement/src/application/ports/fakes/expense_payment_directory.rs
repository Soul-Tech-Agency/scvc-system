use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::expense_payment_directory::{
    ExpensePayment, ExpensePaymentDirectory, ExpenseRef,
};

#[derive(Default)]
pub struct FakeExpensePaymentDirectory {
    payments: Mutex<HashMap<(Uuid, ExpenseRef), ExpensePayment>>,
    calls: Mutex<Vec<Vec<ExpenseRef>>>,
}

impl FakeExpensePaymentDirectory {
    pub fn set(&self, company_id: Uuid, expense: ExpenseRef, payment: ExpensePayment) {
        self.payments
            .lock()
            .unwrap()
            .insert((company_id, expense), payment);
    }

    pub fn calls(&self) -> Vec<Vec<ExpenseRef>> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl ExpensePaymentDirectory for FakeExpensePaymentDirectory {
    async fn payments(
        &self,
        company_id: Uuid,
        expenses: &[ExpenseRef],
    ) -> Result<HashMap<ExpenseRef, ExpensePayment>, UseCaseError> {
        self.calls.lock().unwrap().push(expenses.to_vec());
        let payments = self.payments.lock().unwrap();
        Ok(expenses
            .iter()
            .filter_map(|expense| {
                payments
                    .get(&(company_id, *expense))
                    .map(|payment| (*expense, *payment))
            })
            .collect())
    }
}
