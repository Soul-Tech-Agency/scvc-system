use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{CompanyPurged, Event, EventEnvelope, EventSubscriber, InboxEntry};

use crate::application::usecases::company::purge::{PurgeCompanyRequest, PurgeCompanyUseCase};

pub struct CompanyPurgedSubscriber {
    usecase: PurgeCompanyUseCase,
}

impl CompanyPurgedSubscriber {
    pub fn new(usecase: PurgeCompanyUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for CompanyPurgedSubscriber {
    fn name(&self) -> &'static str {
        "monitoring.CompanyPurged"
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
                PurgeCompanyRequest {
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            cameras = response.data.cameras,
            stream_events = response.data.stream_events,
            "CompanyPurged handled"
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
    use crate::application::repositories::fakes::camera_repository::FakeCameraRepository;
    use crate::application::usecases::fixtures::camera;

    #[tokio::test]
    async fn purges_the_cameras_of_the_purged_company() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));
        let subscriber = CompanyPurgedSubscriber::new(PurgeCompanyUseCase::new(repository.clone()));
        let event = EventEnvelope::new(&Caller::system(None), &CompanyPurged { company_id });

        subscriber.handle(&event).await.unwrap();

        assert!(repository.stored(stored.id()).is_none());
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_fails_without_showing_its_values() {
        let repository = Arc::new(FakeCameraRepository::default());
        let subscriber = CompanyPurgedSubscriber::new(PurgeCompanyUseCase::new(repository));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &CompanyPurged {
                company_id: Uuid::now_v7(),
            },
        );
        event.payload["company_id"] = serde_json::json!(11222333000181_i64);

        let error = subscriber.handle(&event).await.unwrap_err().to_string();

        assert!(!error.contains("11222333000181"), "{error}");
    }
}
