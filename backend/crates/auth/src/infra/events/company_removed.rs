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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::Caller;
    use uuid::Uuid;

    use super::*;

    fn subscriber() -> CompanyRemovedSubscriber {
        CompanyRemovedSubscriber::new(RevokeCompanyKeysUseCase::new(Arc::new(crate::application::repositories::fakes::integration_key_repository::FakeIntegrationKeyRepository::default())))
    }

    #[test]
    fn subscribes_to_companyremoved_with_a_stable_name() {
        let subscriber = subscriber();

        assert_eq!(subscriber.name(), "auth.CompanyRemoved");
        assert_eq!(subscriber.event_type(), "CompanyRemoved");
    }

    #[tokio::test]
    async fn rejects_a_malformed_payload_without_echoing_it() {
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &CompanyRemoved {
                company_id: Uuid::now_v7(),
            },
        );
        event.payload = serde_json::json!({ "company": "Fazenda" });

        let error = subscriber().handle(&event).await.unwrap_err();

        assert_eq!(error.to_string(), "invalid CompanyRemoved payload");
    }
}
