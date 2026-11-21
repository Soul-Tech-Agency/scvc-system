use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, MemberAdded};

use crate::application::usecases::delivery::send_member_added::{
    SendMemberAddedRequest, SendMemberAddedUseCase,
};

pub(crate) struct MemberAddedSubscriber {
    usecase: SendMemberAddedUseCase,
}

impl MemberAddedSubscriber {
    pub(crate) fn new(usecase: SendMemberAddedUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for MemberAddedSubscriber {
    fn name(&self) -> &'static str {
        "notification.MemberAdded"
    }

    fn event_type(&self) -> &'static str {
        MemberAdded::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload = event
            .decode::<MemberAdded>()
            .map_err(|_| "invalid MemberAdded payload")?;
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                SendMemberAddedRequest {
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                    user_id: payload.user_id,
                    company_name: payload.company_name,
                },
            )
            .await?;
        tracing::debug!(
            event_id = %event.id,
            deliveries = response.data.len(),
            "MemberAdded handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::Caller;
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::fakes::FakeMessageGateway;
    use crate::application::ports::fakes::{FakeRecipients, Person};
    use crate::application::repositories::fakes::FakeDeliveries;
    use crate::application::usecases::delivery::Sender;

    fn subscriber(
        repository: &Arc<FakeDeliveries>,
        gateway: &Arc<FakeMessageGateway>,
        recipients: &Arc<FakeRecipients>,
    ) -> MemberAddedSubscriber {
        MemberAddedSubscriber::new(SendMemberAddedUseCase::new(
            Sender::new(repository.clone(), gateway.clone(), "Armazém".into()),
            recipients.clone(),
        ))
    }

    #[tokio::test]
    async fn tells_the_member_of_the_events_company() {
        let repository = FakeDeliveries::new();
        let gateway = FakeMessageGateway::new();
        let recipients = FakeRecipients::new();
        let company_id = Uuid::now_v7();
        let person = Person::new("bia@example.com", "+5514988887777");
        recipients.add_member(company_id, person.clone());
        let event = EventEnvelope::new(
            &Caller::system(None),
            &MemberAdded {
                company_id,
                company_name: "Fazenda Boa Vista".into(),
                user_id: person.user_id,
            },
        );
        let subscriber = subscriber(&repository, &gateway, &recipients);

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        assert_eq!(gateway.sent().len(), 2);
        let state = repository.state();
        assert_eq!(state.inbox.len(), 1);
        assert_eq!(state.inbox[0].subscriber, "notification.MemberAdded");
        assert!(
            state
                .actions
                .iter()
                .all(|a| a.company_id == Some(company_id))
        );
    }

    #[tokio::test]
    async fn rejects_a_malformed_payload() {
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &MemberAdded {
                company_id: Uuid::now_v7(),
                company_name: "Fazenda".into(),
                user_id: Uuid::now_v7(),
            },
        );
        event.payload = serde_json::json!({ "company": "x" });
        let subscriber = subscriber(
            &FakeDeliveries::new(),
            &FakeMessageGateway::new(),
            &FakeRecipients::new(),
        );

        assert!(subscriber.handle(&event).await.is_err());
    }

    #[test]
    fn subscribes_with_a_stable_name() {
        let subscriber = subscriber(
            &FakeDeliveries::new(),
            &FakeMessageGateway::new(),
            &FakeRecipients::new(),
        );

        assert_eq!(subscriber.name(), "notification.MemberAdded");
        assert_eq!(subscriber.event_type(), "MemberAdded");
    }
}
