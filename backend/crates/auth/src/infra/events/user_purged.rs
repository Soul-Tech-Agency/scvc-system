use std::error::Error;

use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, UserPurged};

use super::decode;
use crate::application::usecases::session::purge_user_data::{
    PurgeUserDataRequest, PurgeUserDataUseCase,
};

pub(crate) struct UserPurgedSubscriber {
    usecase: PurgeUserDataUseCase,
}

impl UserPurgedSubscriber {
    pub(crate) fn new(usecase: PurgeUserDataUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for UserPurgedSubscriber {
    fn name(&self) -> &'static str {
        "auth.UserPurged"
    }

    fn event_type(&self) -> &'static str {
        UserPurged::TYPE
    }

    async fn handle(&self, event: &EventEnvelope) -> Result<(), Box<dyn Error + Send + Sync>> {
        let payload = decode::<UserPurged>(event)?;
        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                PurgeUserDataRequest {
                    user_id: payload.user_id,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(
            login_codes = response.data.codes,
            sessions = response.data.sessions,
            "user data purged"
        );
        Ok(())
    }
}
