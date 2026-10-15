use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    CompanyPurgeScheduled, Event, EventEnvelope, EventSubscriber, InboxEntry,
};
use tracing::Instrument;

use super::span;
use crate::application::usecases::delivery::send_company_purge_scheduled::{
    SendCompanyPurgeScheduledRequest, SendCompanyPurgeScheduledUseCase,
};

pub struct CompanyPurgeScheduledSubscriber {
    usecase: SendCompanyPurgeScheduledUseCase,
}

impl CompanyPurgeScheduledSubscriber {
    pub fn new(usecase: SendCompanyPurgeScheduledUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for CompanyPurgeScheduledSubscriber {
    fn name(&self) -> &'static str {
        "notification.CompanyPurgeScheduled"
    }

    fn event_type(&self) -> &'static str {
        CompanyPurgeScheduled::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: CompanyPurgeScheduled = event
            .decode()
            .map_err(|_| "could not decode the CompanyPurgeScheduled payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                SendCompanyPurgeScheduledRequest {
                    company_name: payload.company_name,
                    requested_by: payload.requested_by,
                    purge_at: payload.purge_at,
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
            "CompanyPurgeScheduled handled"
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
    async fn tells_the_owners_of_the_company_in_the_event() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber =
            CompanyPurgeScheduledSubscriber::new(SendCompanyPurgeScheduledUseCase::new(
                repository.clone(),
                Arc::new(
                    FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]),
                ),
                gateway.clone(),
                "Safra".to_string(),
            ));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &CompanyPurgeScheduled {
                company_id,
                company_name: "Fazenda Santa Rita".to_string(),
                requested_by: ana.user_id,
                purge_at: Utc.with_ymd_and_hms(2026, 10, 16, 1, 5, 0).unwrap(),
            },
        );

        subscriber.handle(&event).await.unwrap();

        let sent = gateway.sent();
        assert_eq!(sent.len(), 2);
        assert!(sent[1].body.contains("em 15/10/2026 às 22:05"));
        assert!(repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "notification.CompanyPurgeScheduled",
        }));
    }
}
