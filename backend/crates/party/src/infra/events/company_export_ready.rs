use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    CompanyExportReady, Event, EventEnvelope, EventSubscriber, InboxEntry,
};

use crate::application::usecases::company::purge::{PurgeCompanyRequest, PurgeCompanyUseCase};

pub struct CompanyExportReadySubscriber {
    usecase: PurgeCompanyUseCase,
}

impl CompanyExportReadySubscriber {
    pub fn new(usecase: PurgeCompanyUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for CompanyExportReadySubscriber {
    fn name(&self) -> &'static str {
        "party.CompanyExportReady"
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
                &Actor::system(event.request_id, payload.company_id),
                PurgeCompanyRequest {
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            purged = response.data.is_some(),
            "CompanyExportReady handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{TimeDelta, Utc};
    use shared_kernel::Caller;
    use shared_kernel::value_objects::Channel;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::usecases::fixtures::{company_owned_by, no_files};
    use crate::enterprise::entities::company::Company;

    fn exporting(owner_id: Uuid) -> Company {
        let mut company = company_owned_by(owner_id);
        let request_id = company
            .request_purge(owner_id, Channel::Email)
            .unwrap()
            .id();
        company
            .confirm_purge(request_id, owner_id, Utc::now() - TimeDelta::hours(25))
            .unwrap();
        company.start_purge(Utc::now()).unwrap();
        company
    }

    fn ready(company: &Company, owner_id: Uuid) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(Some(Uuid::now_v7())),
            &CompanyExportReady {
                export_id: Uuid::now_v7(),
                company_id: company.id(),
                company_name: company.name().to_string(),
                requested_by: owner_id,
                owner_ids: vec![owner_id],
                expires_at: Utc::now() + TimeDelta::days(30),
                owners_can_download: true,
            },
        )
    }

    #[tokio::test]
    async fn purges_the_company_of_the_event_and_records_the_inbox_entry() {
        let owner_id = Uuid::now_v7();
        let company = exporting(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let subscriber = CompanyExportReadySubscriber::new(PurgeCompanyUseCase::new(
            repository.clone(),
            no_files(),
        ));
        let event = ready(&company, owner_id);

        subscriber.handle(&event).await.unwrap();

        assert!(repository.stored(company.id()).is_none());
        assert_eq!(repository.events()[0].event_type, "CompanyPurged");
        assert_eq!(
            repository.inbox(),
            [InboxEntry {
                event_id: event.id,
                subscriber: "party.CompanyExportReady",
            }]
        );
    }

    #[tokio::test]
    async fn handles_only_company_export_ready() {
        let subscriber = CompanyExportReadySubscriber::new(PurgeCompanyUseCase::new(
            Arc::new(FakeCompanyRepository::default()),
            no_files(),
        ));

        assert_eq!(subscriber.event_type(), "CompanyExportReady");
        assert_eq!(subscriber.name(), "party.CompanyExportReady");
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_fails_without_showing_its_values() {
        let owner_id = Uuid::now_v7();
        let company = exporting(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let subscriber = CompanyExportReadySubscriber::new(PurgeCompanyUseCase::new(
            repository.clone(),
            no_files(),
        ));
        let mut event = ready(&company, owner_id);
        event.payload = serde_json::json!({ "company_name": "Segredo Ltda" });

        let error = subscriber.handle(&event).await.unwrap_err().to_string();

        assert_eq!(error, "could not decode the CompanyExportReady payload");
        assert!(repository.stored(company.id()).is_some());
    }
}
