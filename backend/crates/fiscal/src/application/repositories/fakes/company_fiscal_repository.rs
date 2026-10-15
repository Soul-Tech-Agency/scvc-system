use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use crate::application::repositories::traits::company_fiscal_repository::{
    CompanyFiscalCounts, CompanyFiscalRepository,
};

#[derive(Default)]
pub struct FakeCompanyFiscalRepository {
    counts: Mutex<HashMap<Uuid, CompanyFiscalCounts>>,
    inbox: Mutex<HashSet<(Uuid, &'static str)>>,
    purged: Mutex<Vec<Uuid>>,
    actions: Mutex<Vec<ActionPerformed>>,
}

impl FakeCompanyFiscalRepository {
    pub fn holding(company_id: Uuid, counts: CompanyFiscalCounts) -> Self {
        let repository = Self::default();
        repository.counts.lock().unwrap().insert(company_id, counts);
        repository
    }

    pub fn purged(&self) -> Vec<Uuid> {
        self.purged.lock().unwrap().clone()
    }

    pub fn recorded(&self, entry: &InboxEntry) -> bool {
        self.inbox
            .lock()
            .unwrap()
            .contains(&(entry.event_id, entry.subscriber))
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }
}

#[async_trait]
impl CompanyFiscalRepository for FakeCompanyFiscalRepository {
    async fn count(&self, company_id: Uuid) -> Result<CompanyFiscalCounts, RepositoryError> {
        Ok(self
            .counts
            .lock()
            .unwrap()
            .get(&company_id)
            .copied()
            .unwrap_or_default())
    }

    async fn purge(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self
            .inbox
            .lock()
            .unwrap()
            .insert((inbox.event_id, inbox.subscriber))
        {
            return Ok(false);
        }
        self.counts.lock().unwrap().remove(&company_id);
        self.purged.lock().unwrap().push(company_id);
        self.actions.lock().unwrap().push(action.clone());
        Ok(true)
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError> {
        self.inbox
            .lock()
            .unwrap()
            .insert((inbox.event_id, inbox.subscriber));
        Ok(())
    }
}
