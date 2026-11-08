use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, FiscalNoteChanged};

use crate::application::usecases::document::fiscal_note::ProjectFiscalNoteUseCase;

/// Keeps `finance.fiscal_notes` (ADR 0016 Decision 6, M5); idempotent by the note's version.
pub struct FiscalNoteChangedSubscriber {
    usecase: ProjectFiscalNoteUseCase,
}

impl FiscalNoteChangedSubscriber {
    pub fn new(usecase: ProjectFiscalNoteUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for FiscalNoteChangedSubscriber {
    fn name(&self) -> &'static str {
        "finance.FiscalNoteChanged"
    }

    fn event_type(&self) -> &'static str {
        FiscalNoteChanged::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: FiscalNoteChanged = event
            .decode()
            .map_err(|_| "could not decode the FiscalNoteChanged payload")?;
        let changed = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                &payload,
            )
            .await?;
        tracing::debug!(event_id = %event.id, changed, "FiscalNoteChanged handled");
        Ok(())
    }
}
