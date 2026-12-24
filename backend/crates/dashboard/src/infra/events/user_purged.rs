use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, UserPurged};

use crate::application::usecases::dashboard::purge_of_user::{
    PurgeUserDashboardsRequest, PurgeUserDashboardsUseCase,
};

pub struct UserPurgedSubscriber {
    usecase: PurgeUserDashboardsUseCase,
}

impl UserPurgedSubscriber {
    pub fn new(usecase: PurgeUserDashboardsUseCase) -> Self {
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
        let request = PurgeUserDashboardsRequest {
            user_id: payload.user_id,
            inbox: InboxEntry {
                event_id: event.id,
                subscriber: self.name(),
            },
        };
        let response = self
            .usecase
            .handle(&Caller::system(event.request_id), request)
            .await?;
        tracing::debug!(event_id = %event.id, dashboards = response.data, "UserPurged handled");
        Ok(())
    }
}
