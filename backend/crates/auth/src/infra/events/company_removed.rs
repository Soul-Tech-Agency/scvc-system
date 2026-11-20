use std::error::Error;

use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{CompanyRemoved, Event, EventEnvelope, EventSubscriber, InboxEntry};

use super::decode;
use crate::application::usecases::integration_key::revoke_company_keys::{
    RevokeCompanyKeysRequest, RevokeCompanyKeysUseCase,
};

pub(crate) struct CompanyRemovedSubscriber {
    usecase: RevokeCompanyKeysUseCase,
}

impl CompanyRemovedSubscriber {
    pub(crate) fn new(usecase: RevokeCompanyKeysUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for CompanyRemovedSubscriber {
    fn name(&self) -> &'static str {
        "auth.CompanyRemoved"
    }

    fn event_type(&self) -> &'static str {
        CompanyRemoved::TYPE
    }

    async fn handle(&self, event: &EventEnvelope) -> Result<(), Box<dyn Error + Send + Sync>> {
        let payload = decode::<CompanyRemoved>(event)?;
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                RevokeCompanyKeysRequest {
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(
            count = response.data,
            "integration keys revoked for removed company"
        );
        Ok(())
    }
}
