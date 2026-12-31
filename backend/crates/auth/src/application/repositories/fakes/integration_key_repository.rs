use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{Inbox, paginate};
use crate::application::repositories::traits::integration_key_repository::{
    IntegrationKeyRepository, KEYS_OF_A_COMPANY_CONFLICT,
};
use crate::enterprise::entities::integration_key::{IntegrationKey, KEYS_OF_A_COMPANY};

fn shares_a_name(stored: &IntegrationKey, other: &IntegrationKey) -> bool {
    stored.id() != other.id()
        && stored.company_id() == other.company_id()
        && stored.revoked_at().is_none()
        && other.revoked_at().is_none()
        && stored.name() == other.name()
}

#[derive(Default)]
pub struct FakeIntegrationKeyRepository {
    keys: Mutex<Vec<IntegrationKey>>,
    actions: Mutex<Vec<ActionPerformed>>,
    inbox: Inbox,
}

impl FakeIntegrationKeyRepository {
    pub fn with(keys: Vec<IntegrationKey>) -> Self {
        Self {
            keys: Mutex::new(keys),
            ..Self::default()
        }
    }

    pub fn all(&self) -> Vec<IntegrationKey> {
        self.keys.lock().unwrap().clone()
    }

    pub fn stored(&self, id: Uuid) -> Option<IntegrationKey> {
        self.all().into_iter().find(|key| key.id() == id)
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn inbox_contains(&self, entry: &InboxEntry) -> bool {
        self.inbox.contains(entry)
    }

    fn active(&self, company_id: Uuid) -> Vec<IntegrationKey> {
        let mut keys: Vec<IntegrationKey> = self
            .all()
            .into_iter()
            .filter(|key| key.company_id() == company_id && key.revoked_at().is_none())
            .collect();
        keys.sort_by_key(|key| std::cmp::Reverse((key.created_at(), key.id())));
        keys
    }
}

#[async_trait]
impl IntegrationKeyRepository for FakeIntegrationKeyRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<IntegrationKey>, RepositoryError> {
        Ok(self
            .active(company_id)
            .into_iter()
            .find(|key| key.id() == id))
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<IntegrationKey>, RepositoryError> {
        Ok(paginate(self.active(company_id), page))
    }

    async fn active_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(self
            .active(company_id)
            .iter()
            .map(IntegrationKey::id)
            .collect())
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self
            .active(company_id)
            .iter()
            .any(|key| key.name() == name && Some(key.id()) != except))
    }

    async fn register(
        &self,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        if self.active(key.company_id()).len() as i64 >= KEYS_OF_A_COMPANY {
            return Err(RepositoryError::Conflict(
                KEYS_OF_A_COMPANY_CONFLICT.to_string(),
            ));
        }
        let mut keys = self.keys.lock().unwrap();
        if keys
            .iter()
            .any(|stored| stored.id() == key.id() || shares_a_name(stored, key))
        {
            return Err(RepositoryError::Conflict(
                "integration_keys_company_name_key".to_string(),
            ));
        }
        keys.push(key.clone());
        drop(keys);
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn save(
        &self,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut keys = self.keys.lock().unwrap();
        if keys.iter().any(|stored| shares_a_name(stored, key)) {
            return Err(RepositoryError::Conflict(
                "integration_keys_company_name_key".to_string(),
            ));
        }
        let Some(stored) = keys.iter_mut().find(|stored| {
            stored.id() == key.id()
                && stored.company_id() == key.company_id()
                && stored.revoked_at().is_none()
        }) else {
            return Err(RepositoryError::Conflict(
                "auth.integration_keys".to_string(),
            ));
        };
        *stored = key.clone();
        drop(keys);
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn update(
        &self,
        previous: &IntegrationKey,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let unchanged = self.stored(previous.id()).is_some_and(|stored| {
            stored.name() == previous.name() && stored.permissions() == previous.permissions()
        });
        if !unchanged {
            return Err(RepositoryError::Conflict(
                "auth.integration_keys".to_string(),
            ));
        }
        self.save(key, action).await
    }

    async fn revoke(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        revoked_at: DateTime<Utc>,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self.inbox.record(inbox) {
            return Ok(false);
        }
        let mut keys = self.keys.lock().unwrap();
        let mut revoked = 0;
        for key in keys.iter_mut().filter(|key| {
            key.company_id() == company_id && ids.contains(&key.id()) && key.revoked_at().is_none()
        }) {
            key.revoke(revoked_at);
            revoked += 1;
        }
        drop(keys);
        if revoked > 0 {
            self.actions.lock().unwrap().push(action.clone());
        }
        Ok(true)
    }

    async fn count_of_company(&self, company_id: Uuid) -> Result<i64, RepositoryError> {
        Ok(self
            .all()
            .iter()
            .filter(|key| key.company_id() == company_id)
            .count() as i64)
    }

    async fn purge_company(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self.inbox.record(inbox) {
            return Ok(false);
        }
        let mut keys = self.keys.lock().unwrap();
        let before = keys.len();
        keys.retain(|key| key.company_id() != company_id);
        let purged = before - keys.len();
        drop(keys);
        if purged > 0 {
            self.actions.lock().unwrap().push(action.clone());
        }
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        self.inbox.record(entry);
        Ok(())
    }
}

pub struct FakeKeyReadBeforeItsRevocation {
    stale: IntegrationKey,
    inner: Arc<FakeIntegrationKeyRepository>,
}

impl FakeKeyReadBeforeItsRevocation {
    pub fn new(stale: IntegrationKey, inner: Arc<FakeIntegrationKeyRepository>) -> Self {
        Self { stale, inner }
    }
}

#[async_trait]
impl IntegrationKeyRepository for FakeKeyReadBeforeItsRevocation {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<IntegrationKey>, RepositoryError> {
        if id == self.stale.id() && company_id == self.stale.company_id() {
            return Ok(Some(self.stale.clone()));
        }
        self.inner.find_by_id(company_id, id).await
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<IntegrationKey>, RepositoryError> {
        self.inner.list(company_id, page).await
    }

    async fn active_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, RepositoryError> {
        self.inner.active_ids(company_id).await
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        self.inner.name_taken(company_id, name, except).await
    }

    async fn register(
        &self,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.inner.register(key, action).await
    }

    async fn save(
        &self,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.inner.save(key, action).await
    }

    async fn update(
        &self,
        previous: &IntegrationKey,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.inner.update(previous, key, action).await
    }

    async fn revoke(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        revoked_at: DateTime<Utc>,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        self.inner
            .revoke(company_id, ids, revoked_at, action, inbox)
            .await
    }

    async fn count_of_company(&self, company_id: Uuid) -> Result<i64, RepositoryError> {
        self.inner.count_of_company(company_id).await
    }

    async fn purge_company(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        self.inner.purge_company(company_id, action, inbox).await
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        self.inner.record_inbox(entry).await
    }
}
