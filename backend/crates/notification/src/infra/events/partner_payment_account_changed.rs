use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, PartnerPaymentAccountChanged,
};
use tracing::Instrument;

use super::span;
use crate::application::usecases::delivery::send_payment_account_changed::{
    SendPaymentAccountChangedRequest, SendPaymentAccountChangedUseCase,
};

pub struct PartnerPaymentAccountChangedSubscriber {
    usecase: SendPaymentAccountChangedUseCase,
}

impl PartnerPaymentAccountChangedSubscriber {
    pub fn new(usecase: SendPaymentAccountChangedUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for PartnerPaymentAccountChangedSubscriber {
    fn name(&self) -> &'static str {
        "notification.PartnerPaymentAccountChanged"
    }

    fn event_type(&self) -> &'static str {
        PartnerPaymentAccountChanged::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: PartnerPaymentAccountChanged = event
            .decode()
            .map_err(|_| "could not decode the PartnerPaymentAccountChanged payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                SendPaymentAccountChangedRequest {
                    company_name: payload.company_name,
                    partner_name: payload.partner_name,
                    method: payload.method,
                    change: payload.change,
                    primary: payload.primary,
                    changed_by: payload.changed_by,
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
            "PartnerPaymentAccountChanged handled"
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
    use crate::application::ports::recipient_directory::Recipient;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::application::usecases::delivery::fixtures::{ana, owner};

    #[tokio::test]
    async fn tells_the_owners_of_the_company_in_the_event() {
        let (company_id, ana) = (Uuid::now_v7(), ana());
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber =
            PartnerPaymentAccountChangedSubscriber::new(SendPaymentAccountChangedUseCase::new(
                repository.clone(),
                Arc::new(
                    FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]),
                ),
                gateway.clone(),
                "Safra".to_string(),
            ));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &PartnerPaymentAccountChanged {
                company_id,
                company_name: "Fazenda Santa Rita".to_string(),
                partner_id: Uuid::now_v7(),
                partner_name: "João".to_string(),
                account_id: Uuid::now_v7(),
                method: "pix".to_string(),
                change: "added".to_string(),
                primary: false,
                changed_by: Some(ana.user_id),
            },
        );

        subscriber.handle(&event).await.unwrap();

        let sent = gateway.sent();
        assert_eq!(sent.len(), 2);
        assert_eq!(
            sent[0].subject.as_deref(),
            Some("Forma de pagamento de João cadastrada")
        );
        assert!(repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "notification.PartnerPaymentAccountChanged",
        }));
    }

    struct Setup {
        repository: Arc<FakeDeliveryRepository>,
        gateway: Arc<FakeMessageGateway>,
        subscriber: PartnerPaymentAccountChangedSubscriber,
    }

    fn setup(company_id: Uuid, owner_of_the_company: &Recipient) -> Setup {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber =
            PartnerPaymentAccountChangedSubscriber::new(SendPaymentAccountChangedUseCase::new(
                repository.clone(),
                Arc::new(
                    FakeRecipientDirectory::default()
                        .with_members(company_id, vec![owner(owner_of_the_company)]),
                ),
                gateway.clone(),
                "Safra".to_string(),
            ));
        Setup {
            repository,
            gateway,
            subscriber,
        }
    }

    fn event(company_id: Uuid, method: &str) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(None),
            &PartnerPaymentAccountChanged {
                company_id,
                company_name: "Fazenda Santa Rita".to_string(),
                partner_id: Uuid::now_v7(),
                partner_name: "João".to_string(),
                account_id: Uuid::now_v7(),
                method: method.to_string(),
                change: "added".to_string(),
                primary: false,
                changed_by: None,
            },
        )
    }

    #[tokio::test]
    async fn an_unknown_method_fails_the_event_and_sends_nothing() {
        let (company_id, ana) = (Uuid::now_v7(), ana());
        let setup = setup(company_id, &ana);
        let event = event(company_id, "ted");

        let result = setup.subscriber.handle(&event).await;

        assert!(result.is_err());
        assert!(setup.gateway.sent().is_empty());
        assert!(setup.repository.all().is_empty());
        assert!(!setup.repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "notification.PartnerPaymentAccountChanged",
        }));
    }

    #[tokio::test]
    async fn a_payload_that_cannot_be_decoded_fails_the_event_and_sends_nothing() {
        let (company_id, ana) = (Uuid::now_v7(), ana());
        let setup = setup(company_id, &ana);
        let mut event = event(company_id, "pix");
        event.payload = serde_json::json!({ "company_id": company_id });

        let result = setup.subscriber.handle(&event).await;

        assert!(result.is_err());
        assert!(setup.gateway.sent().is_empty());
    }

    #[tokio::test]
    async fn a_payload_without_changed_by_is_told_as_coming_from_an_integration() {
        let (company_id, ana) = (Uuid::now_v7(), ana());
        let setup = setup(company_id, &ana);
        let mut event = event(company_id, "pix");
        event.payload.as_object_mut().unwrap().remove("changed_by");

        setup.subscriber.handle(&event).await.unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 2);
        assert!(sent[0].body.starts_with("Uma integração cadastrou"));
    }
}
