use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{CompanyPurged, Event, EventEnvelope, EventSubscriber, InboxEntry};

use crate::application::usecases::company_data::purge::{
    PurgeCompanyDataRequest, PurgeCompanyDataUseCase,
};

pub struct CompanyPurgedSubscriber {
    usecase: PurgeCompanyDataUseCase,
}

impl CompanyPurgedSubscriber {
    pub fn new(usecase: PurgeCompanyDataUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for CompanyPurgedSubscriber {
    fn name(&self) -> &'static str {
        "printable_forms.CompanyPurged"
    }

    fn event_type(&self) -> &'static str {
        CompanyPurged::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: CompanyPurged = event
            .decode()
            .map_err(|_| "could not decode the CompanyPurged payload")?;
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                PurgeCompanyDataRequest {
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(
            event_id = %event.id,
            issued_forms = response.data.map(|counts| counts.issued_forms),
            "CompanyPurged handled"
        );
        Ok(())
    }
}
