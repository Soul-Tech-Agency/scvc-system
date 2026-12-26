use std::collections::HashMap;

use async_trait::async_trait;
use finance::{PayableExpense, PayablePayment};
use procurement::{ExpenseOrigin, ExpensePayment, ExpenseRef};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct FinanceExpensePaymentDirectory {
    pool: PgPool,
}

impl FinanceExpensePaymentDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl procurement::ExpensePaymentDirectory for FinanceExpensePaymentDirectory {
    async fn payments(
        &self,
        company_id: Uuid,
        expenses: &[ExpenseRef],
    ) -> Result<HashMap<ExpenseRef, ExpensePayment>, UseCaseError> {
        let payables: Vec<PayableExpense> = expenses
            .iter()
            .map(|expense| match expense.origin {
                ExpenseOrigin::Title => PayableExpense::Title(expense.origin_id),
                ExpenseOrigin::InputPurchase => PayableExpense::InputPurchase(expense.origin_id),
            })
            .collect();
        let found = finance::find_payable_payments(&self.pool, company_id, &payables).await?;
        Ok(found
            .into_iter()
            .map(|(payable, payment)| {
                let (origin, origin_id) = match payable {
                    PayableExpense::Title(id) => (ExpenseOrigin::Title, id),
                    PayableExpense::InputPurchase(id) => (ExpenseOrigin::InputPurchase, id),
                };
                let payment = match payment {
                    PayablePayment::Open => ExpensePayment::Open,
                    PayablePayment::Partial => ExpensePayment::Partial,
                    PayablePayment::Paid => ExpensePayment::Paid,
                };
                (ExpenseRef { origin, origin_id }, payment)
            })
            .collect())
    }
}
