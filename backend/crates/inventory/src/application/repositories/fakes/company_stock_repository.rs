use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use crate::application::repositories::traits::company_stock_repository::{
    CompanyStockCounts, CompanyStockRepository, RecordPurge,
};

#[derive(Default)]
pub struct FakeCompanyStockRepository {
    counts: Mutex<Option<(Uuid, CompanyStockCounts)>>,
    purged: Mutex<Vec<Uuid>>,
    inbox: Mutex<HashSet<(Uuid, &'static str)>>,
    actions: Mutex<Vec<ActionPerformed>>,
}

impl FakeCompanyStockRepository {
    pub fn holding(company_id: Uuid, counts: CompanyStockCounts) -> Self {
        Self {
            counts: Mutex::new(Some((company_id, counts))),
            ..Self::default()
        }
    }

    pub fn purged(&self) -> Vec<Uuid> {
        self.purged.lock().unwrap().clone()
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn recorded(&self, inbox: &InboxEntry) -> bool {
        self.inbox
            .lock()
            .unwrap()
            .contains(&(inbox.event_id, inbox.subscriber))
    }

    fn record(&self, inbox: &InboxEntry) -> bool {
        self.inbox
            .lock()
            .unwrap()
            .insert((inbox.event_id, inbox.subscriber))
    }
}

#[async_trait]
impl CompanyStockRepository for FakeCompanyStockRepository {
    async fn count(&self, company_id: Uuid) -> Result<CompanyStockCounts, RepositoryError> {
        Ok(self
            .counts
            .lock()
            .unwrap()
            .filter(|(stored, _)| *stored == company_id)
            .map(|(_, counts)| counts)
            .unwrap_or_default())
    }

    async fn purge(
        &self,
        company_id: Uuid,
        inbox: &InboxEntry,
        record: RecordPurge<'_>,
    ) -> Result<Option<CompanyStockCounts>, RepositoryError> {
        if !self.record(inbox) {
            return Ok(None);
        }
        let counts = self.count(company_id).await?;
        self.purged.lock().unwrap().push(company_id);
        self.actions.lock().unwrap().push(record(&counts));
        Ok(Some(counts))
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError> {
        self.record(inbox);
        Ok(())
    }
}
