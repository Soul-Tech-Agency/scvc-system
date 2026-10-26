use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use crate::application::repositories::traits::{
    CompanyDataCounts, CompanyDataRepository, DryingCostItemRepository,
};
use crate::enterprise::entities::drying_cost_items::DryingCostItems;

#[derive(Default)]
pub struct FakeStore {
    cost_items: Mutex<Vec<DryingCostItems>>,
    actions: Mutex<Vec<ActionPerformed>>,
    inbox: Mutex<HashSet<(Uuid, &'static str)>>,
}

impl FakeStore {
    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn cost_items(&self, company_id: Uuid) -> Option<DryingCostItems> {
        self.cost_items
            .lock()
            .unwrap()
            .iter()
            .find(|items| items.company_id() == company_id)
            .cloned()
    }

    fn first_entry(&self, entry: &InboxEntry) -> bool {
        self.inbox
            .lock()
            .unwrap()
            .insert((entry.event_id, entry.subscriber))
    }
}

#[async_trait]
impl DryingCostItemRepository for FakeStore {
    async fn find(&self, company_id: Uuid) -> Result<DryingCostItems, RepositoryError> {
        Ok(self
            .cost_items(company_id)
            .unwrap_or_else(|| DryingCostItems::restore(company_id, Vec::new())))
    }

    async fn replace(
        &self,
        items: &DryingCostItems,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut stored = self.cost_items.lock().unwrap();
        stored.retain(|existing| existing.company_id() != items.company_id());
        stored.push(items.clone());
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }
}

#[async_trait]
impl CompanyDataRepository for FakeStore {
    async fn count(&self, company_id: Uuid) -> Result<CompanyDataCounts, RepositoryError> {
        Ok(CompanyDataCounts {
            cost_items: self
                .cost_items(company_id)
                .map_or(0, |items| items.items().len() as i64),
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
        self.cost_items
            .lock()
            .unwrap()
            .retain(|items| items.company_id() != company_id);
        self.actions.lock().unwrap().push(action.clone());
        Ok(true)
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError> {
        self.first_entry(inbox);
        Ok(())
    }
}

impl FakeStore {
    pub fn replace_for_test(&self, company_id: Uuid, items: &[(Uuid, i32)]) {
        let items = DryingCostItems::new(company_id, items).unwrap();
        let mut stored = self.cost_items.lock().unwrap();
        stored.retain(|existing| existing.company_id() != company_id);
        stored.push(items);
    }
}
