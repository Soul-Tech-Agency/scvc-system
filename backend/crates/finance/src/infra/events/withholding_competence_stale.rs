use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, WithholdingCompetenceStale};

use crate::application::usecases::withholding_competence::refresh::RefreshCompetenceUseCase;

/// Resolves the purchases a live trigger left stale (ADR 0028 Delta 2 §2); retried by the
/// outbox while an apply holds the company's competence lock.
pub struct WithholdingCompetenceStaleSubscriber {
    usecase: RefreshCompetenceUseCase,
}

impl WithholdingCompetenceStaleSubscriber {
    pub fn new(usecase: RefreshCompetenceUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for WithholdingCompetenceStaleSubscriber {
    fn name(&self) -> &'static str {
        "finance.WithholdingCompetenceStale"
    }

    fn event_type(&self) -> &'static str {
        WithholdingCompetenceStale::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: WithholdingCompetenceStale = event
            .decode()
            .map_err(|_| "could not decode the WithholdingCompetenceStale payload")?;
        self.usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                &payload,
            )
            .await?;
        tracing::debug!(event_id = %event.id, "WithholdingCompetenceStale handled");
        Ok(())
    }
}
