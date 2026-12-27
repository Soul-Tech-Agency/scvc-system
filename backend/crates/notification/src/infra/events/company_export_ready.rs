use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{
    CompanyExportReady, Event, EventEnvelope, EventSubscriber, InboxEntry,
};
use tracing::Instrument;

use super::span;
use crate::application::usecases::delivery::send_company_export_ready::{
    SendCompanyExportReadyRequest, SendCompanyExportReadyUseCase,
};

pub struct CompanyExportReadySubscriber {
    usecase: SendCompanyExportReadyUseCase,
}

impl CompanyExportReadySubscriber {
    pub fn new(usecase: SendCompanyExportReadyUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for CompanyExportReadySubscriber {
    fn name(&self) -> &'static str {
        "notification.CompanyExportReady"
    }

    fn event_type(&self) -> &'static str {
        CompanyExportReady::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: CompanyExportReady = event
            .decode()
            .map_err(|_| "could not decode the CompanyExportReady payload")?;

        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                SendCompanyExportReadyRequest {
                    company_name: payload.company_name,
                    requested_by: payload.requested_by,
                    owner_ids: payload.owner_ids,
                    expires_at: payload.expires_at,
                    owners_can_download: payload.owners_can_download,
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
            "CompanyExportReady handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::application::ports::fakes::recipient_directory::FakeRecipientDirectory;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::application::usecases::delivery::fixtures::{ana, bruno};
    use crate::enterprise::value_objects::delivery::template::Template;

    #[tokio::test]
    async fn tells_the_requester_and_the_other_owners_of_the_event() {
        let (ana, bruno) = (ana(), bruno());
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let subscriber = CompanyExportReadySubscriber::new(SendCompanyExportReadyUseCase::new(
            repository.clone(),
            Arc::new(
                FakeRecipientDirectory::default().with_users(vec![ana.clone(), bruno.clone()]),
            ),
            gateway.clone(),
            "Safra".to_string(),
        ));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &CompanyExportReady {
                export_id: Uuid::now_v7(),
                company_id: Uuid::now_v7(),
                company_name: "Fazenda Santa Rita".to_string(),
                requested_by: ana.user_id,
                owner_ids: vec![ana.user_id, bruno.user_id],
                expires_at: Utc.with_ymd_and_hms(2026, 11, 15, 2, 0, 0).unwrap(),
                owners_can_download: true,
            },
        );

        subscriber.handle(&event).await.unwrap();

        let templates: Vec<Template> = gateway
            .sent()
            .iter()
            .map(|message| message.template)
            .collect();
        assert_eq!(
            templates,
            [
                Template::CompanyExportReady,
                Template::CompanyExportReady,
                Template::CompanyPurgedNotice,
                Template::CompanyPurgedNotice,
            ]
        );
        assert!(repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "notification.CompanyExportReady",
        }));
    }
}
