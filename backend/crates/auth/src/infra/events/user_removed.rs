use std::error::Error;

use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, UserRemoved};

use super::decode;
use crate::application::usecases::session::end_user_sessions::{
    EndUserSessionsRequest, EndUserSessionsUseCase,
};

pub(crate) struct UserRemovedSubscriber {
    usecase: EndUserSessionsUseCase,
}

impl UserRemovedSubscriber {
    pub(crate) fn new(usecase: EndUserSessionsUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for UserRemovedSubscriber {
    fn name(&self) -> &'static str {
        "auth.UserRemoved"
    }

    fn event_type(&self) -> &'static str {
        UserRemoved::TYPE
    }

    async fn handle(&self, event: &EventEnvelope) -> Result<(), Box<dyn Error + Send + Sync>> {
        let payload = decode::<UserRemoved>(event)?;
        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                EndUserSessionsRequest {
                    user_id: payload.user_id,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(count = response.data, "sessions ended for removed user");
        Ok(())
    }
}
