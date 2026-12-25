use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::value_objects::expense_link::ExpenseOrigin;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ExpenseRef {
    pub origin: ExpenseOrigin,
    pub origin_id: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpensePayment {
    Open,
    Partial,
    Paid,
}

#[async_trait]
pub trait ExpensePaymentDirectory: Send + Sync {
    async fn payments(
        &self,
        company_id: Uuid,
        expenses: &[ExpenseRef],
    ) -> Result<HashMap<ExpenseRef, ExpensePayment>, UseCaseError>;
}
