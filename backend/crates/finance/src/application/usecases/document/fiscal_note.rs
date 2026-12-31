//! Finance's projection of fiscal's notes (Decision 6, Amendment 3 M5), fed by
//! `FiscalNoteChanged` (subscriber `finance.FiscalNoteChanged`).
use shared_kernel::{Actor, UseCaseError};

use std::sync::Arc;

use crate::application::repositories::traits::document_repository::{
    DocumentRepository, FiscalNote,
};
use crate::application::usecases::{invalid, require_system};
use shared_kernel::events::FiscalNoteChanged;

pub struct ProjectFiscalNoteUseCase {
    documents: Arc<dyn DocumentRepository>,
}

impl ProjectFiscalNoteUseCase {
    pub fn new(documents: Arc<dyn DocumentRepository>) -> Self {
        Self { documents }
    }

    /// Upserts the note by version (an older event changes nothing) and fills
    /// `fiscal_invoice_id` on the finance nota fiscal of the same key. An issued note is
    /// active only once authorized, a received one while not removed; `operation = 'title'`
    /// maps to the projection's `title_id` (Amendment 4).
    pub async fn handle(
        &self,
        actor: &Actor,
        event: &FiscalNoteChanged,
    ) -> Result<bool, UseCaseError> {
        require_system(actor)?;
        if !matches!(event.direction.as_str(), "issued" | "received") {
            return Err(invalid("direction", "Direção da nota inválida."));
        }
        let (operation, operation_id, title_id) = match event.operation.as_deref() {
            Some("title") => (None, None, event.operation_id),
            Some(operation @ ("sale" | "purchase" | "freight" | "input_purchase")) => {
                (Some(operation.to_string()), event.operation_id, None)
            }
            Some(_) => return Err(invalid("operation", "Operação da nota inválida.")),
            None => (None, None, None),
        };
        let operation_id = operation.as_ref().and(operation_id);
        let operation = operation.filter(|_| operation_id.is_some());
        let purged = event.status == "purged";
        let (operation, operation_id, title_id) = if purged {
            (None, None, None)
        } else {
            (operation, operation_id, title_id)
        };
        if !FiscalNoteChanged::STATUSES.contains(&event.status.as_str()) {
            return Err(invalid("status", "Situação da nota inválida."));
        }
        Ok(self
            .documents
            .project_fiscal_note(&FiscalNote {
                invoice_id: event.invoice_id,
                company_id: event.company_id,
                access_key: event.access_key.clone().filter(|_| !purged),
                direction: event.direction.clone(),
                active: event.status == "active",
                operation,
                operation_id,
                title_id,
                version: event.version,
                purged,
                issued_on: event.issued_on,
                replay: event.replay,
                number: event.number,
                homologation: event.homologation,
                request_id: actor.caller().request_id(),
            })
            .await?)
    }
}
