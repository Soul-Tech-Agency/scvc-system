use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, MemberAdded};
use tracing::Instrument;

use super::span;
use crate::application::usecases::delivery::send_member_added::{
    SendMemberAddedRequest, SendMemberAddedUseCase,
};

pub struct MemberAddedSubscriber {
    usecase: SendMemberAddedUseCase,
}

impl MemberAddedSubscriber {
    pub fn new(usecase: SendMemberAddedUseCase) -> Self {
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
        let payload: MemberAdded = event
            .decode()
            .map_err(|_| "could not decode the MemberAdded payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                SendMemberAddedRequest {
                    user_id: payload.user_id,
                    company_name: payload.company_name,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .instrument(span(self.name(), event))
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
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::application::ports::fakes::recipient_directory::FakeRecipientDirectory;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::application::usecases::delivery::fixtures::{ana, member};

    #[tokio::test]
    async fn tells_the_member_of_the_event_in_its_company() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber = MemberAddedSubscriber::new(SendMemberAddedUseCase::new(
            repository.clone(),
            Arc::new(
                FakeRecipientDirectory::default().with_members(company_id, vec![member(&ana)]),
            ),
            gateway.clone(),
            "Safra".to_string(),
            None,
        ));
        let event = EventEnvelope::new(
            &Caller::system(Some(Uuid::now_v7())),
            &MemberAdded {
                company_id,
                company_name: "Cerealista Boa Safra".to_string(),
                user_id: ana.user_id,
            },
        );

        subscriber.handle(&event).await.unwrap();

        let sent = gateway.sent();
        assert_eq!(sent.len(), 2);
        assert_eq!(
            sent[0].subject.as_deref(),
            Some("Você foi adicionado à companhia Cerealista Boa Safra")
        );
        let actions = repository.actions();
        assert_eq!(actions[0].company_id, Some(company_id));
        assert_eq!(actions[0].request_id, event.request_id);
        assert!(repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "notification.MemberAdded",
        }));
    }
}
