use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{ContactVerified, Event, EventEnvelope, EventSubscriber, InboxEntry};

use crate::application::usecases::user::verify_contact::{
    VerifyContactRequest, VerifyContactUseCase,
};

pub(crate) struct ContactVerifiedSubscriber {
    usecase: VerifyContactUseCase,
}

impl ContactVerifiedSubscriber {
    pub(crate) fn new(usecase: VerifyContactUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for ContactVerifiedSubscriber {
    fn name(&self) -> &'static str {
        "party.ContactVerified"
    }

    fn event_type(&self) -> &'static str {
        ContactVerified::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload = event
            .decode::<ContactVerified>()
            .map_err(|_| "invalid ContactVerified payload")?;
        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                VerifyContactRequest {
                    user_id: payload.user_id,
                    channel: payload.channel,
                    destination: payload.destination,
                    at: event.occurred_at,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(
            event_id = %event.id,
            verified = response.data.is_some(),
            "ContactVerified handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;
    use shared_kernel::value_objects::Channel;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::enterprise::entities::user::tests::user;

    #[tokio::test]
    async fn verifies_the_contact_once_per_event_at_its_time() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let subscriber = ContactVerifiedSubscriber::new(VerifyContactUseCase::new(fake.clone()));
        let event = EventEnvelope::new(
            &Caller::new(None, CallerKind::Anonymous),
            &ContactVerified {
                user_id: user.id(),
                channel: Channel::Email,
                destination: "ana@example.com".into(),
            },
        );

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let stored = fake.user(user.id()).unwrap();
        assert_eq!(stored.email_verified_at(), Some(event.occurred_at));
        assert_eq!(fake.actions().len(), 1);
    }
}
