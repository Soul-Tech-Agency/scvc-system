use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{CompanyPurged, Event, EventEnvelope, EventSubscriber, InboxEntry};

use crate::application::usecases::dashboard::purge_of_company::{
    PurgeCompanyDashboardsRequest, PurgeCompanyDashboardsUseCase,
};

pub struct CompanyPurgedSubscriber {
    usecase: PurgeCompanyDashboardsUseCase,
}

impl CompanyPurgedSubscriber {
    pub fn new(usecase: PurgeCompanyDashboardsUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for CompanyPurgedSubscriber {
    fn name(&self) -> &'static str {
        "dashboard.CompanyPurged"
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
        let request = PurgeCompanyDashboardsRequest {
            inbox: InboxEntry {
                event_id: event.id,
                subscriber: self.name(),
            },
        };
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                request,
            )
            .await?;
        tracing::debug!(event_id = %event.id, dashboards = response.data, "CompanyPurged handled");
        Ok(())
    }
}
