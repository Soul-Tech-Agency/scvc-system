use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{
    ContactChangeConfirmed, Event, EventEnvelope, EventSubscriber, InboxEntry,
};

use crate::application::usecases::user::apply_contact_change::{
    ApplyContactChangeRequest, ApplyContactChangeUseCase,
};

pub struct ContactChangeConfirmedSubscriber {
    usecase: ApplyContactChangeUseCase,
}

impl ContactChangeConfirmedSubscriber {
    pub fn new(usecase: ApplyContactChangeUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for ContactChangeConfirmedSubscriber {
    fn name(&self) -> &'static str {
        "party.ContactChangeConfirmed"
    }

    fn event_type(&self) -> &'static str {
        ContactChangeConfirmed::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: ContactChangeConfirmed = event
            .decode()
            .map_err(|_| "could not decode the ContactChangeConfirmed payload")?;

        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                ApplyContactChangeRequest {
                    user_id: payload.user_id,
                    channel: payload.channel,
                    destination: payload.destination,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            applied = response.data.is_some(),
            "ContactChangeConfirmed handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::value_objects::Channel;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::contact_change_repository::FakeContactChangeRepository;
    use crate::application::repositories::fakes::user_repository::FakeUserRepository;
    use crate::application::usecases::fixtures::ana;
    use crate::enterprise::entities::contact_change::ContactChange;
    use crate::enterprise::value_objects::contact::Contact;

    fn subscriber(
        users: &Arc<FakeUserRepository>,
        changes: &Arc<FakeContactChangeRepository>,
    ) -> ContactChangeConfirmedSubscriber {
        ContactChangeConfirmedSubscriber::new(ApplyContactChangeUseCase::new(
            users.clone(),
            changes.clone(),
        ))
    }

    fn confirmed(user_id: Uuid, destination: &str) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(Some(Uuid::now_v7())),
            &ContactChangeConfirmed {
                user_id,
                channel: Channel::Email,
                destination: destination.to_string(),
            },
        )
    }

    #[tokio::test]
    async fn applies_the_pending_change_of_the_event_and_records_the_inbox_entry() {
        let user = ana();
        let users = Arc::new(FakeUserRepository::with(vec![user.clone()]));
        let change =
            ContactChange::new(user.id(), Contact::parse("nova@example.com").unwrap()).unwrap();
        let changes = Arc::new(FakeContactChangeRepository::with(
            users.clone(),
            vec![change],
        ));
        let event = confirmed(user.id(), "nova@example.com");

        subscriber(&users, &changes).handle(&event).await.unwrap();

        assert_eq!(
            users.stored(user.id()).unwrap().email().unwrap().as_str(),
            "nova@example.com"
        );
        assert_eq!(
            changes.inbox(),
            [InboxEntry {
                event_id: event.id,
                subscriber: "party.ContactChangeConfirmed",
            }]
        );
    }

    #[tokio::test]
    async fn handles_only_contact_change_confirmed() {
        let users = Arc::new(FakeUserRepository::default());
        let changes = Arc::new(FakeContactChangeRepository::new(users.clone()));
        let subscriber = subscriber(&users, &changes);

        assert_eq!(subscriber.event_type(), "ContactChangeConfirmed");
        assert_eq!(subscriber.name(), "party.ContactChangeConfirmed");
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_fails_without_showing_its_values() {
        let user = ana();
        let users = Arc::new(FakeUserRepository::with(vec![user.clone()]));
        let changes = Arc::new(FakeContactChangeRepository::new(users.clone()));
        let mut event = confirmed(user.id(), "nova@example.com");
        event.payload["destination"] = serde_json::json!(5514977776666_i64);

        let error = subscriber(&users, &changes)
            .handle(&event)
            .await
            .unwrap_err()
            .to_string();

        assert!(!error.contains("5514977776666"), "{error}");
        assert!(changes.inbox().is_empty());
        assert_eq!(users.stored(user.id()), Some(user));
    }
}
