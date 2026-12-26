use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use super::FakeProcurement;
use crate::application::repositories::traits::company_data_repository::{
    CompanyDataRepository, CompanyProcurementCounts,
};

#[async_trait]
impl CompanyDataRepository for FakeProcurement {
    async fn count(&self, company_id: Uuid) -> Result<CompanyProcurementCounts, RepositoryError> {
        let state = self.state();
        let requests: Vec<_> = state
            .requests
            .iter()
            .filter(|request| request.company_id() == company_id)
            .collect();
        Ok(CompanyProcurementCounts {
            purchase_requests: requests.len() as i64,
            quotes: requests
                .iter()
                .map(|request| request.quotes().len() as i64)
                .sum(),
            quote_files: 0,
            request_marks: requests
                .iter()
                .filter(|request| request.mark().is_some())
                .count() as i64,
            settings: state
                .settings
                .iter()
                .filter(|settings| settings.company_id() == company_id)
                .count() as i64,
        })
    }

    async fn purge(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        if !state.record_inbox(inbox) {
            return Ok(false);
        }
        state
            .requests
            .retain(|request| request.company_id() != company_id);
        state
            .settings
            .retain(|settings| settings.company_id() != company_id);
        state
            .attempts
            .retain(|(attempt, _)| attempt.company_id != company_id);
        state.actions.push(action.clone());
        Ok(true)
    }

    async fn receive(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError> {
        Ok(self.state().record_inbox(inbox))
    }
}
