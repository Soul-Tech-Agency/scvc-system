use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{CompanyRemoved, Event, EventEnvelope, EventSubscriber, InboxEntry};

use crate::application::usecases::company::remove_cameras::{
    RemoveCompanyCamerasRequest, RemoveCompanyCamerasUseCase,
};

pub struct CompanyRemovedSubscriber {
    usecase: RemoveCompanyCamerasUseCase,
}

impl CompanyRemovedSubscriber {
    pub fn new(usecase: RemoveCompanyCamerasUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for CompanyRemovedSubscriber {
    fn name(&self) -> &'static str {
        "monitoring.CompanyRemoved"
    }

    fn event_type(&self) -> &'static str {
        CompanyRemoved::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: CompanyRemoved = event
            .decode()
            .map_err(|_| "could not decode the CompanyRemoved payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                RemoveCompanyCamerasRequest {
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(event_id = %event.id, removed = response.data.len(), "CompanyRemoved handled");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::Caller;
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::fakes::media_server::FakeMediaServer;
    use crate::application::ports::fakes::clock::FixedClock;
    use crate::application::repositories::fakes::camera_repository::FakeCameraRepository;
    use crate::application::usecases::fixtures::camera;

    #[tokio::test]
    async fn removes_the_cameras_of_the_removed_company_and_records_the_inbox() {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let repository = Arc::new(FakeCameraRepository::with(vec![stored.clone()]));
        let media_server = Arc::new(FakeMediaServer::failing());
        let subscriber = CompanyRemovedSubscriber::new(RemoveCompanyCamerasUseCase::new(
            repository.clone(),
            Some(media_server),
            Arc::new(FixedClock::default()),
        ));
        let event = EventEnvelope::new(&Caller::system(None), &CompanyRemoved { company_id });

        subscriber.handle(&event).await.unwrap();

        assert!(repository.stored(stored.id()).unwrap().is_removed());
        assert!(repository.inbox_contains(&InboxEntry {
            event_id: event.id,
            subscriber: "monitoring.CompanyRemoved",
        }));
    }
}
