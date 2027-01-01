//! User (FIS-P6, 2026-12-29): a sale whose NF-e the tax office authorized, or hasn't answered yet, is
//! neither undone nor loses its price while the note stands: the note is canceled first. A correction
//! letter doesn't free it, because by law it changes no value, quantity, price or buyer. The refusal
//! says the money there is to reverse (`paid`) too, so nobody cancels a note and only then hears of it.
use shared_kernel::{Actor, Detailed, DetailedStatus, DomainError, PathMessage, UseCaseError};
use uuid::Uuid;

use crate::application::ports::fiscal_note_directory::{FiscalNoteDirectory, SaleNote};

/// 422 `sale_invoiced` when the sale the stock is about to undo has a note. The sale is read before
/// this and held at that version after it, so a note sent in between isn't missed.
pub async fn refuse_undo(
    notes: &dyn FiscalNoteDirectory,
    actor: &Actor,
    sale_id: Uuid,
    paid: Option<&UseCaseError>,
) -> Result<(), UseCaseError> {
    let found = notes.sale_notes(actor.company_id(), &[sale_id]).await?;
    let Some(note) = found.first() else {
        return Ok(());
    };
    let reads = reads_notes(actor);
    let name = match reads {
        true => format!("A nota fiscal {}", note.number),
        false => "A nota fiscal".to_string(),
    };
    let (state, what) = match (note.processing, reads) {
        (true, _) => ("em processamento na SEFAZ", "Espere a resposta"),
        (false, true) => ("autorizada", "Cancele a nota"),
        (false, false) => (
            "autorizada",
            "Peça a quem cuida das notas para cancelar a nota",
        ),
    };
    Err(refusal(
        actor,
        &found,
        format!("{name} desta venda está {state}. {what} antes de desfazer a venda."),
        paid,
    ))
}

/// 422 `sale_invoiced` when a load that would go back to waiting for a price has a note.
pub async fn refuse_release(
    notes: &dyn FiscalNoteDirectory,
    actor: &Actor,
    sale_ids: &[Uuid],
    paid: Option<&UseCaseError>,
) -> Result<(), UseCaseError> {
    if sale_ids.is_empty() {
        return Ok(());
    }
    let found = notes.sale_notes(actor.company_id(), sale_ids).await?;
    if found.is_empty() {
        return Ok(());
    }
    let (numbers, what) = match reads_notes(actor) {
        true => {
            let numbers: Vec<&str> = found.iter().map(|note| note.number.as_str()).collect();
            (format!(": {}", numbers.join(", ")), "Cancele as notas")
        }
        false => (
            String::new(),
            "Peça a quem cuida das notas para cancelar as notas",
        ),
    };
    Err(refusal(
        actor,
        &found,
        format!(
            "Esta fixação deu o preço de vendas com nota fiscal autorizada ou em processamento na SEFAZ{numbers}. {what} antes de remover a fixação."
        ),
        paid,
    ))
}

fn reads_notes(actor: &Actor) -> bool {
    actor.has("invoice:read")
}

fn refusal(
    actor: &Actor,
    notes: &[SaleNote],
    mut message: String,
    paid: Option<&UseCaseError>,
) -> UseCaseError {
    let mut details = Vec::new();
    if reads_notes(actor) {
        details.extend(notes.iter().flat_map(|note| {
            [
                PathMessage::new("invoice_id", note.invoice_id.to_string()),
                PathMessage::new("invoice_number", note.number.as_str()),
            ]
        }));
    }
    let also = match paid {
        Some(UseCaseError::Detailed(paid)) => {
            details.extend(paid.details.iter().cloned());
            Some(&paid.message)
        }
        Some(UseCaseError::Domain(DomainError::Rule { message, .. })) => Some(message),
        _ => None,
    };
    if let Some(also) = also {
        message.push(' ');
        message.push_str(also);
    }
    Detailed::new(
        DetailedStatus::UnprocessableEntity,
        "sale_invoiced",
        message,
    )
    .with_details(details)
    .into()
}
