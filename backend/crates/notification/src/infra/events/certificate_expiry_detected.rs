use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    CertificateExpiryDetected, Event, EventEnvelope, EventSubscriber, InboxEntry,
};
use tracing::Instrument;

use super::span;
use crate::application::usecases::delivery::send_certificate_alert::{
    SendCertificateAlertRequest, SendCertificateAlertUseCase,
};

pub struct CertificateExpiryDetectedSubscriber {
    usecase: SendCertificateAlertUseCase,
}

impl CertificateExpiryDetectedSubscriber {
    pub fn new(usecase: SendCertificateAlertUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for CertificateExpiryDetectedSubscriber {
    fn name(&self) -> &'static str {
        "notification.CertificateExpiryDetected"
    }

    fn event_type(&self) -> &'static str {
        CertificateExpiryDetected::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: CertificateExpiryDetected = event
            .decode()
            .map_err(|_| "could not decode the CertificateExpiryDetected payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                SendCertificateAlertRequest {
                    company_name: payload.company_name,
                    expires_at: payload.expires_at,
                    days_left: payload.days_left,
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
            "CertificateExpiryDetected handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{TimeZone, Utc};
    use shared_kernel::Caller;
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::application::ports::fakes::recipient_directory::FakeRecipientDirectory;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::application::usecases::delivery::fixtures::{ana, owner};

    #[tokio::test]
    async fn warns_the_owners_of_the_company_in_the_event() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber =
            CertificateExpiryDetectedSubscriber::new(SendCertificateAlertUseCase::new(
                repository.clone(),
                Arc::new(
                    FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]),
                ),
                gateway.clone(),
                "Safra".to_string(),
            ));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &CertificateExpiryDetected {
                company_id,
                company_name: "Cerealista Boa Safra".to_string(),
                expires_at: Utc.with_ymd_and_hms(2026, 11, 13, 15, 0, 0).unwrap(),
                days_left: 0,
            },
        );

        subscriber.handle(&event).await.unwrap();

        let sent = gateway.sent();
        assert_eq!(sent.len(), 2);
        assert_eq!(
            sent[0].subject.as_deref(),
            Some("Certificado digital vence hoje")
        );
        assert!(repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "notification.CertificateExpiryDetected",
        }));
    }
}
