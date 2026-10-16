use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    CompanyExportRequested, Event, EventEnvelope, EventSubscriber, InboxEntry,
};
use tracing::Instrument;

use super::span;
use crate::application::usecases::company_export::register::{
    RegisterCompanyExportRequest, RegisterCompanyExportUseCase,
};

pub struct CompanyExportRequestedSubscriber {
    usecase: RegisterCompanyExportUseCase,
}

impl CompanyExportRequestedSubscriber {
    pub fn new(usecase: RegisterCompanyExportUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for CompanyExportRequestedSubscriber {
    fn name(&self) -> &'static str {
        "data_export.CompanyExportRequested"
    }

    fn event_type(&self) -> &'static str {
        CompanyExportRequested::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: CompanyExportRequested = event
            .decode()
            .map_err(|_| "could not decode the CompanyExportRequested payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                RegisterCompanyExportRequest {
                    purge_request_id: payload.purge_request_id,
                    company_name: payload.company_name,
                    requested_by: payload.requested_by,
                    owner_ids: payload.owner_ids,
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
            export_id = ?response.data.as_ref().map(|export| export.id()),
            "CompanyExportRequested handled"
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
    use crate::application::repositories::fakes::company_export_repository::FakeCompanyExportRepository;
    use crate::enterprise::value_objects::company_export::export_status::ExportStatus;

    #[tokio::test]
    async fn registers_the_export_of_the_company_in_the_event() {
        let repository = Arc::new(FakeCompanyExportRepository::default());
        let subscriber = CompanyExportRequestedSubscriber::new(RegisterCompanyExportUseCase::new(
            repository.clone(),
        ));
        let (company_id, requested_by) = (Uuid::now_v7(), Uuid::now_v7());
        let event = EventEnvelope::new(
            &Caller::system(None),
            &CompanyExportRequested {
                purge_request_id: Uuid::now_v7(),
                company_id,
                company_name: "Cerealista Boa Safra".to_string(),
                requested_by,
                owner_ids: vec![requested_by],
            },
        );

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let exports = repository.all();
        assert_eq!(exports.len(), 1);
        assert_eq!(exports[0].company_id(), company_id);
        assert_eq!(exports[0].requested_by(), requested_by);
        assert_eq!(exports[0].status(), ExportStatus::Building);
        assert!(repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "data_export.CompanyExportRequested",
        }));
    }
}
