use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, MemberRemoved};

use crate::application::usecases::dashboard::delete_of_member::{
    DeleteMemberDashboardRequest, DeleteMemberDashboardUseCase,
};

pub struct MemberRemovedSubscriber {
    usecase: DeleteMemberDashboardUseCase,
}

impl MemberRemovedSubscriber {
    pub fn new(usecase: DeleteMemberDashboardUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for MemberRemovedSubscriber {
    fn name(&self) -> &'static str {
        "dashboard.MemberRemoved"
    }

    fn event_type(&self) -> &'static str {
        MemberRemoved::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: MemberRemoved = event
            .decode()
            .map_err(|_| "could not decode the MemberRemoved payload")?;
        let request = DeleteMemberDashboardRequest {
            user_id: payload.user_id,
            removed_at: payload.removed_at,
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
        tracing::debug!(event_id = %event.id, deleted = response.data, "MemberRemoved handled");
        Ok(())
    }
}
