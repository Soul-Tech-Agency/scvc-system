use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use crate::application::repositories::{DeliveryRepository, PurgeAction};
use crate::enterprise::entities::Delivery;

#[derive(Default)]
pub(crate) struct State {
    pub(crate) deliveries: Vec<Delivery>,
    pub(crate) inbox: Vec<InboxEntry>,
    pub(crate) actions: Vec<ActionPerformed>,
}

#[derive(Default)]
pub(crate) struct FakeDeliveries {
    state: Mutex<State>,
}

impl FakeDeliveries {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub(crate) fn add(&self, delivery: Delivery) {
        self.state().deliveries.push(delivery);
    }
}

#[async_trait]
impl DeliveryRepository for FakeDeliveries {
    async fn purge_sent_before(
        &self,
        before: DateTime<Utc>,
        limit: i64,
    ) -> Result<u64, RepositoryError> {
        let mut state = self.state();
        let mut ids: Vec<(DateTime<Utc>, Uuid)> = state
            .deliveries
            .iter()
            .filter(|d| d.sent_at() < before)
            .map(|d| (d.sent_at(), d.id()))
            .collect();
        ids.sort();
        ids.truncate(usize::try_from(limit).unwrap());
        state
            .deliveries
            .retain(|d| !ids.contains(&(d.sent_at(), d.id())));
        Ok(ids.len() as u64)
    }

    async fn record_action(&self, action: &ActionPerformed) -> Result<(), RepositoryError> {
        self.state().actions.push(action.clone());
        Ok(())
    }

    async fn is_processed(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError> {
        Ok(self.state().inbox.contains(inbox))
    }

    async fn list_by_event(&self, event_id: Uuid) -> Result<Vec<Delivery>, RepositoryError> {
        Ok(self
            .state()
            .deliveries
            .iter()
            .filter(|d| d.event_id() == event_id)
            .cloned()
            .collect())
    }

    async fn register(
        &self,
        delivery: &Delivery,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut state = self.state();
        if state.deliveries.iter().any(|d| {
            d.event_id() == delivery.event_id()
                && d.user_id() == delivery.user_id()
                && d.channel() == delivery.channel()
        }) {
            return Err(RepositoryError::Conflict(
                "deliveries_event_user_channel_key".into(),
            ));
        }
        state.deliveries.push(delivery.clone());
        state.actions.push(action.clone());
        Ok(())
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        if state.inbox.contains(inbox) {
            return Ok(false);
        }
        state.inbox.push(inbox.clone());
        Ok(true)
    }

    async fn purge_user(
        &self,
        user_id: Uuid,
        inbox: &InboxEntry,
        action: &PurgeAction<'_>,
    ) -> Result<Option<u64>, RepositoryError> {
        let mut state = self.state();
        if state.inbox.contains(inbox) {
            return Ok(None);
        }
        let before = state.deliveries.len();
        state.deliveries.retain(|d| d.user_id() != user_id);
        let deleted = (before - state.deliveries.len()) as u64;
        state.inbox.push(inbox.clone());
        state.actions.push(action(deleted));
        Ok(Some(deleted))
    }
}
