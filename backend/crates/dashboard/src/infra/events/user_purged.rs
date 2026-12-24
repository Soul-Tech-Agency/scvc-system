use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, UserPurged};

use crate::application::usecases::dashboard::purge::{
    PurgeDashboardsRequest, PurgeDashboardsUseCase,
};

pub struct UserPurgedSubscriber {
    usecase: PurgeDashboardsUseCase,
}

impl UserPurgedSubscriber {
    pub fn new(usecase: PurgeDashboardsUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for UserPurgedSubscriber {
    fn name(&self) -> &'static str {
        "dashboard.UserPurged"
    }

    fn event_type(&self) -> &'static str {
        UserPurged::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: UserPurged = event
            .decode()
            .map_err(|_| "could not decode the UserPurged payload")?;
        let request = PurgeDashboardsRequest {
            inbox: InboxEntry {
                event_id: event.id,
                subscriber: self.name(),
            },
        };
        let response = self
            .usecase
            .of_user(&Caller::system(event.request_id), payload.user_id, request)
            .await?;
        tracing::debug!(event_id = %event.id, dashboards = response.data, "UserPurged handled");
        Ok(())
    }
}
