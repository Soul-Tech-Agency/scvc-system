use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, UserPurgeConfirmed,
};

use crate::application::usecases::user::confirm_purge::{
    ConfirmUserPurgeRequest, ConfirmUserPurgeUseCase,
};

pub(crate) struct UserPurgeConfirmedSubscriber {
    usecase: ConfirmUserPurgeUseCase,
}

impl UserPurgeConfirmedSubscriber {
    pub(crate) fn new(usecase: ConfirmUserPurgeUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for UserPurgeConfirmedSubscriber {
    fn name(&self) -> &'static str {
        "party.UserPurgeConfirmed"
    }

    fn event_type(&self) -> &'static str {
        UserPurgeConfirmed::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload = event
            .decode::<UserPurgeConfirmed>()
            .map_err(|_| "invalid UserPurgeConfirmed payload")?;
        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                ConfirmUserPurgeRequest {
                    purge_request_id: payload.purge_request_id,
                    user_id: payload.user_id,
                    confirmed_at: event.occurred_at,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(
            event_id = %event.id,
            scheduled = response.data.is_some(),
            "UserPurgeConfirmed handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, SubsecRound};
    use shared_kernel::CallerKind;
    use shared_kernel::value_objects::Channel;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::enterprise::entities::UserPurgeRequest;
    use crate::enterprise::value_objects::UserPurgeStatus;

    #[tokio::test]
    async fn schedules_the_purge_once_24_hours_after_the_event() {
        let fake = FakeParty::new();
        let user_id = Uuid::now_v7();
        let request = UserPurgeRequest::new(user_id, Channel::Email);
        fake.add_purge_request(request.clone());
        let subscriber =
            UserPurgeConfirmedSubscriber::new(ConfirmUserPurgeUseCase::new(fake.clone()));
        let event = EventEnvelope::new(
            &Caller::new(None, CallerKind::User(user_id)),
            &UserPurgeConfirmed {
                purge_request_id: request.id(),
                user_id,
            },
        );

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let stored = fake.purge_request(request.id()).unwrap();
        assert_eq!(stored.status(), UserPurgeStatus::Scheduled);
        assert_eq!(
            stored.purge_at(),
            Some(event.occurred_at.trunc_subsecs(6) + Duration::hours(24))
        );
        assert_eq!(fake.actions().len(), 1);
    }

    #[tokio::test]
    async fn rejects_a_malformed_payload() {
        let subscriber =
            UserPurgeConfirmedSubscriber::new(ConfirmUserPurgeUseCase::new(FakeParty::new()));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &UserPurgeConfirmed {
                purge_request_id: Uuid::now_v7(),
                user_id: Uuid::now_v7(),
            },
        );
        event.payload = serde_json::json!({ "bad": true });

        let error = subscriber.handle(&event).await.unwrap_err();

        assert_eq!(error.to_string(), "invalid UserPurgeConfirmed payload");
    }
}
