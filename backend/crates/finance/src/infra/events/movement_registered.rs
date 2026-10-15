use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, MovementRegistered,
};

use crate::application::usecases::movement::apply::{ApplyMovementRequest, ApplyMovementUseCase};

pub struct MovementRegisteredSubscriber {
    usecase: ApplyMovementUseCase,
}

impl MovementRegisteredSubscriber {
    pub fn new(usecase: ApplyMovementUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for MovementRegisteredSubscriber {
    fn name(&self) -> &'static str {
        "finance.MovementRegistered"
    }

    fn event_type(&self) -> &'static str {
        MovementRegistered::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: MovementRegistered = event
            .decode()
            .map_err(|_| "could not decode the MovementRegistered payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                ApplyMovementRequest {
                    movement: payload,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            outcome = response.data.name(),
            "MovementRegistered handled"
        );
        Ok(())
    }
}
