use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::value_objects::Channel;
use uuid::Uuid;

use crate::application::repositories::traits::delivery_repository::DeliveryRepository;
use crate::enterprise::entities::delivery::Delivery;
use crate::enterprise::value_objects::delivery::template::Template;

#[derive(Default)]
pub struct FakeDeliveryRepository {
    deliveries: Mutex<Vec<Delivery>>,
    actions: Mutex<Vec<ActionPerformed>>,
    inbox: Mutex<HashSet<(Uuid, &'static str)>>,
}

impl FakeDeliveryRepository {
    pub fn with(deliveries: Vec<Delivery>) -> Self {
        Self {
            deliveries: Mutex::new(deliveries),
            ..Self::default()
        }
    }

    pub fn all(&self) -> Vec<Delivery> {
        self.deliveries.lock().unwrap().clone()
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn inbox_has(&self, entry: &InboxEntry) -> bool {
        self.inbox
            .lock()
            .unwrap()
            .contains(&(entry.event_id, entry.subscriber))
    }

    fn record(&self, entry: &InboxEntry) -> bool {
        self.inbox
            .lock()
            .unwrap()
            .insert((entry.event_id, entry.subscriber))
    }
}

#[async_trait]
impl DeliveryRepository for FakeDeliveryRepository {
    async fn inbox_contains(&self, entry: &InboxEntry) -> Result<bool, RepositoryError> {
        Ok(self.inbox_has(entry))
    }

    async fn list_of_event(&self, event_id: Uuid) -> Result<Vec<Delivery>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .filter(|delivery| delivery.event_id() == event_id)
            .collect())
    }

    async fn register(
        &self,
        delivery: &Delivery,
        action: &ActionPerformed,
        inbox: Option<&InboxEntry>,
    ) -> Result<(), RepositoryError> {
        let mut deliveries = self.deliveries.lock().unwrap();
        if deliveries.iter().any(|saved| {
            saved.event_id() == delivery.event_id()
                && saved.user_id() == delivery.user_id()
                && saved.channel() == delivery.channel()
        }) {
            return Err(RepositoryError::Conflict(
                "deliveries_event_user_channel_key".to_string(),
            ));
        }
        deliveries.push(delivery.clone());
        self.actions.lock().unwrap().push(action.clone());
        if let Some(entry) = inbox {
            self.record(entry);
        }
        Ok(())
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        self.record(entry);
        Ok(())
    }

    async fn count_of_user(&self, user_id: Uuid) -> Result<i64, RepositoryError> {
        Ok(self
            .all()
            .iter()
            .filter(|delivery| delivery.user_id() == user_id)
            .count() as i64)
    }

    async fn count_since(
        &self,
        user_id: Uuid,
        channel: Channel,
        template: Template,
        since: DateTime<Utc>,
    ) -> Result<i64, RepositoryError> {
        Ok(self
            .all()
            .iter()
            .filter(|delivery| {
                delivery.user_id() == user_id
                    && delivery.channel() == channel
                    && delivery.template() == template
                    && delivery.sent_at() > since
            })
            .count() as i64)
    }

    async fn purge_user(
        &self,
        user_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self.record(inbox) {
            return Ok(false);
        }
        self.deliveries
            .lock()
            .unwrap()
            .retain(|delivery| delivery.user_id() != user_id);
        self.actions.lock().unwrap().push(action.clone());
        Ok(true)
    }
}
