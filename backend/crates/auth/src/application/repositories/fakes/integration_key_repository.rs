use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::repositories::traits::integration_key_repository::IntegrationKeyRepository;
use crate::enterprise::entities::integration_key::IntegrationKey;

#[derive(Default)]
pub(crate) struct FakeIntegrationKeyRepository {
    pub(crate) keys: Mutex<Vec<IntegrationKey>>,
    pub(crate) actions: Mutex<Vec<ActionPerformed>>,
    pub(crate) inbox: Mutex<HashSet<(Uuid, &'static str)>>,
    pub(crate) conflict_on_write: Mutex<Option<String>>,
}

impl FakeIntegrationKeyRepository {
    pub(crate) fn insert(&self, key: IntegrationKey) {
        self.keys.lock().unwrap().push(key);
    }

    pub(crate) fn all(&self) -> Vec<IntegrationKey> {
        self.keys.lock().unwrap().clone()
    }

    fn replace_active(&self, key: &IntegrationKey) -> bool {
        let mut keys = self.keys.lock().unwrap();
        match keys
            .iter_mut()
            .find(|stored| stored.id() == key.id() && stored.revoked_at().is_none())
        {
            Some(stored) => {
                *stored = key.clone();
                true
            }
            None => false,
        }
    }
}

#[async_trait]
impl IntegrationKeyRepository for FakeIntegrationKeyRepository {
    async fn exists_name(
        &self,
        company_id: Uuid,
        name: &str,
        except_id: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.keys.lock().unwrap().iter().any(|key| {
            key.company_id() == company_id
                && key.name() == name
                && key.revoked_at().is_none()
                && Some(key.id()) != except_id
        }))
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<IntegrationKey>, RepositoryError> {
        Ok(self
            .keys
            .lock()
            .unwrap()
            .iter()
            .find(|key| {
                key.id() == id && key.company_id() == company_id && key.revoked_at().is_none()
            })
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<IntegrationKey>, RepositoryError> {
        let mut items: Vec<IntegrationKey> = self
            .keys
            .lock()
            .unwrap()
            .iter()
            .filter(|key| key.company_id() == company_id && key.revoked_at().is_none())
            .cloned()
            .collect();
        items.sort_by_key(|key| std::cmp::Reverse((key.created_at(), key.id())));
        let total = items.len() as i64;
        let items = items
            .into_iter()
            .skip(page.offset() as usize)
            .take(page.limit() as usize)
            .collect();
        Ok(Page { items, total })
    }

    async fn register(
        &self,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        if let Some(constraint) = self.conflict_on_write.lock().unwrap().clone() {
            return Err(RepositoryError::Conflict(constraint));
        }
        self.keys.lock().unwrap().push(key.clone());
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn update(
        &self,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        if let Some(constraint) = self.conflict_on_write.lock().unwrap().clone() {
            return Err(RepositoryError::Conflict(constraint));
        }
        if !self.replace_active(key) {
            return Ok(false);
        }
        self.actions.lock().unwrap().push(action.clone());
        Ok(true)
    }

    async fn revoke(
        &self,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        if !self.replace_active(key) {
            return Ok(false);
        }
        self.actions.lock().unwrap().push(action.clone());
        Ok(true)
    }

    async fn count_active(&self, company_id: Uuid) -> Result<u64, RepositoryError> {
        Ok(self
            .keys
            .lock()
            .unwrap()
            .iter()
            .filter(|key| key.company_id() == company_id && key.revoked_at().is_none())
            .count() as u64)
    }

    async fn revoke_company(
        &self,
        company_id: Uuid,
        now: DateTime<Utc>,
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
        for key in self.keys.lock().unwrap().iter_mut() {
            if key.company_id() == company_id {
                key.revoke(now);
            }
        }
        self.actions.lock().unwrap().push(action.clone());
        Ok(true)
    }
}
