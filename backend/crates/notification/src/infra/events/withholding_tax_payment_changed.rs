use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, WithholdingTaxPaymentChanged,
};
use tracing::Instrument;

use super::span;
use crate::application::usecases::delivery::send_withholding_tax_payment_changed::{
    SendWithholdingTaxPaymentChangedRequest, SendWithholdingTaxPaymentChangedUseCase,
};

pub struct WithholdingTaxPaymentChangedSubscriber {
    usecase: SendWithholdingTaxPaymentChangedUseCase,
}

impl WithholdingTaxPaymentChangedSubscriber {
    pub fn new(usecase: SendWithholdingTaxPaymentChangedUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for WithholdingTaxPaymentChangedSubscriber {
    fn name(&self) -> &'static str {
        "notification.WithholdingTaxPaymentChanged"
    }

    fn event_type(&self) -> &'static str {
        WithholdingTaxPaymentChanged::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: WithholdingTaxPaymentChanged = event
            .decode()
            .map_err(|_| "could not decode the WithholdingTaxPaymentChanged payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                SendWithholdingTaxPaymentChangedRequest {
                    tax_name: payload.tax_name,
                    previous_payee_name: payload.previous_payee_name,
                    payee_name: payload.payee_name,
                    previous_due_day: payload.previous_due_day,
                    due_day: payload.due_day,
                    changed_by: payload.changed_by,
                    previous_due_day_adjustment: payload.previous_due_day_adjustment,
                    due_day_adjustment: payload.due_day_adjustment,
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
            "WithholdingTaxPaymentChanged handled"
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
    use crate::application::usecases::delivery::fixtures::{ana, owner};

    struct Setup {
        repository: Arc<FakeDeliveryRepository>,
        gateway: Arc<FakeMessageGateway>,
        subscriber: WithholdingTaxPaymentChangedSubscriber,
    }

    fn setup(company_id: Uuid) -> Setup {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber = WithholdingTaxPaymentChangedSubscriber::new(
            SendWithholdingTaxPaymentChangedUseCase::new(
                repository.clone(),
                Arc::new(
                    FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]),
                ),
                gateway.clone(),
                "Safra".to_string(),
            ),
        );
        Setup {
            repository,
            gateway,
            subscriber,
        }
    }

    fn event(company_id: Uuid) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(None),
            &WithholdingTaxPaymentChanged {
                company_id,
                tax_id: Uuid::now_v7(),
                tax_name: "Funrural".to_string(),
                previous_payee_id: Uuid::now_v7(),
                previous_payee_name: Some("Receita Federal".to_string()),
                payee_id: Uuid::now_v7(),
                payee_name: Some("Posto Estrada".to_string()),
                previous_due_day: 20,
                due_day: 20,
                changed_by: None,
                previous_due_day_adjustment: None,
                due_day_adjustment: None,
            },
        )
    }

    #[tokio::test]
    async fn tells_the_owners_of_the_company_in_the_event() {
        let company_id = Uuid::now_v7();
        let setup = setup(company_id);
        let event = event(company_id);

        setup.subscriber.handle(&event).await.unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 2);
        assert_eq!(
            sent[0].subject.as_deref(),
            Some("Pagamento do imposto Funrural alterado")
        );
        assert!(setup.repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "notification.WithholdingTaxPaymentChanged",
        }));
    }

    #[tokio::test]
    async fn a_payload_without_payee_names_or_author_is_still_told() {
        let company_id = Uuid::now_v7();
        let setup = setup(company_id);
        let mut event = event(company_id);
        let payload = event.payload.as_object_mut().unwrap();
        for field in ["previous_payee_name", "payee_name", "changed_by"] {
            payload.remove(field);
        }

        setup.subscriber.handle(&event).await.unwrap();

        let body = &setup.gateway.sent()[0].body;
        assert!(
            body.starts_with("Uma integração alterou o pagamento do imposto Funrural. Antes, ele era pago a um parceiro removido"),
            "{body}"
        );
    }

    #[tokio::test]
    async fn a_payload_that_cannot_be_decoded_fails_the_event_and_sends_nothing() {
        let company_id = Uuid::now_v7();
        let setup = setup(company_id);
        let mut event = event(company_id);
        event.payload = serde_json::json!({ "company_id": company_id });

        let result = setup.subscriber.handle(&event).await;

        assert!(result.is_err());
        assert!(setup.gateway.sent().is_empty());
    }
}
