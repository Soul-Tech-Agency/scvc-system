use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::Channel;
use uuid::Uuid;

use super::user_repository::FakeUserRepository;
use crate::application::repositories::traits::contact_change_repository::ContactChangeRepository;
use crate::enterprise::entities::contact_change::ContactChange;

#[derive(Default)]
pub struct FakeContactChangeRepository {
    changes: Mutex<Vec<ContactChange>>,
    users: Arc<FakeUserRepository>,
    actions: Mutex<Vec<ActionPerformed>>,
    events: Mutex<Vec<EventEnvelope>>,
    inbox: Mutex<Vec<InboxEntry>>,
}

impl FakeContactChangeRepository {
    pub fn new(users: Arc<FakeUserRepository>) -> Self {
        Self {
            users,
            ..Self::default()
        }
    }

    pub fn with(users: Arc<FakeUserRepository>, changes: Vec<ContactChange>) -> Self {
        Self {
            changes: Mutex::new(changes),
            users,
            ..Self::default()
        }
    }

    pub fn all(&self) -> Vec<ContactChange> {
        self.changes.lock().unwrap().clone()
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<EventEnvelope> {
        self.events.lock().unwrap().clone()
    }

    pub fn inbox(&self) -> Vec<InboxEntry> {
        self.inbox.lock().unwrap().clone()
    }

    fn record_entry(&self, entry: &InboxEntry) -> bool {
        let mut inbox = self.inbox.lock().unwrap();
        if inbox.contains(entry) {
            return false;
        }
        inbox.push(*entry);
        true
    }

    fn take(&self, change: &ContactChange) -> bool {
        let mut changes = self.changes.lock().unwrap();
        let before = changes.len();
        changes.retain(|stored| stored.id() != change.id());
        changes.len() != before
    }

    fn record(&self, action: &ActionPerformed, events: &[EventEnvelope]) {
        self.actions.lock().unwrap().push(action.clone());
        self.events.lock().unwrap().extend_from_slice(events);
    }
}

#[async_trait]
impl ContactChangeRepository for FakeContactChangeRepository {
    async fn find(
        &self,
        user_id: Uuid,
        channel: Channel,
    ) -> Result<Option<ContactChange>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .find(|change| change.user_id() == user_id && change.channel() == channel))
    }

    async fn register(
        &self,
        change: &ContactChange,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut changes = self.changes.lock().unwrap();
        changes.retain(|stored| {
            stored.user_id() != change.user_id() || stored.channel() != change.channel()
        });
        changes.push(change.clone());
        drop(changes);
        self.record(action, events);
        Ok(())
    }

    async fn apply(
        &self,
        change: &ContactChange,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if self
            .users
            .contact_taken_by_another(change.user_id(), change.contact())
        {
            return Err(RepositoryError::Conflict("party.users".to_string()));
        }
        if !self.record_entry(inbox) {
            return Ok(false);
        }
        if !self.take(change) {
            return Ok(false);
        }
        if !self
            .users
            .change_contact(change.user_id(), change.contact())
        {
            self.changes.lock().unwrap().push(change.clone());
            self.inbox.lock().unwrap().retain(|entry| entry != inbox);
            return Err(RepositoryError::Conflict("party.users".to_string()));
        }
        self.record(action, &[]);
        Ok(true)
    }

    async fn remove(
        &self,
        change: &ContactChange,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self.record_entry(inbox) {
            return Ok(false);
        }
        if !self.take(change) {
            return Ok(false);
        }
        self.record(action, &[]);
        Ok(true)
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError> {
        self.record_entry(inbox);
        Ok(())
    }
}
