use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::employee_history::EmployeeHistory;

#[derive(Default)]
pub struct FakeEmployeeHistory(pub Vec<Uuid>);

#[async_trait]
impl EmployeeHistory for FakeEmployeeHistory {
    async fn partner_ids(&self, _company_id: Uuid) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(self.0.clone())
    }
}

pub fn no_employees() -> Arc<dyn EmployeeHistory> {
    Arc::new(FakeEmployeeHistory::default())
}
