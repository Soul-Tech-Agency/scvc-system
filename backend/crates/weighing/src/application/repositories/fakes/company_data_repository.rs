use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use super::store::FakeStore;
use crate::application::repositories::traits::company_data_repository::{
    CompanyDataCounts, CompanyDataRepository,
};

#[async_trait]
impl CompanyDataRepository for FakeStore {
    async fn count(&self, company_id: Uuid) -> Result<CompanyDataCounts, RepositoryError> {
        let count = |found: usize| found as i64;
        Ok(CompanyDataCounts {
            scales: count(
                self.scales
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|scale| scale.company_id() == company_id)
                    .count(),
            ),
            tickets: count(
                self.tickets()
                    .iter()
                    .filter(|ticket| ticket.company_id() == company_id)
                    .count(),
            ),
            participant_aliases: count(
                self.participant_aliases()
                    .iter()
                    .filter(|alias| alias.company_id() == company_id)
                    .count(),
            ),
            product_aliases: count(
                self.product_aliases()
                    .iter()
                    .filter(|alias| alias.company_id() == company_id)
                    .count(),
            ),
            discount_aliases: count(
                self.discount_aliases()
                    .iter()
                    .filter(|alias| alias.company_id() == company_id)
                    .count(),
            ),
            write_idempotency: count(
                self.attempts
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|(attempt, _)| attempt.company_id == company_id)
                    .count(),
            ),
        })
    }

    async fn purge(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self.first_entry(inbox) {
            return Ok(false);
        }
        self.tickets
            .lock()
            .unwrap()
            .retain(|ticket| ticket.company_id() != company_id);
        self.participant_aliases
            .lock()
            .unwrap()
            .retain(|alias| alias.company_id() != company_id);
        self.product_aliases
            .lock()
            .unwrap()
            .retain(|alias| alias.company_id() != company_id);
        self.discount_aliases
            .lock()
            .unwrap()
            .retain(|alias| alias.company_id() != company_id);
        self.scales
            .lock()
            .unwrap()
            .retain(|scale| scale.company_id() != company_id);
        self.attempts
            .lock()
            .unwrap()
            .retain(|(attempt, _)| attempt.company_id != company_id);
        self.manual_counters.lock().unwrap().remove(&company_id);
        self.record(action, &[]);
        Ok(true)
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError> {
        self.first_entry(inbox);
        Ok(())
    }
}
