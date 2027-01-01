use async_trait::async_trait;
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use super::closed_months::connections_apart;
use super::finance_operation_directory::purchase_ref;

/// `weighing::NoteSupplies` over fiscal's note of the ticket and finance's purchase of supplies of
/// that note, asked only when there is a note (#184).
pub struct FiscalNoteSupplies {
    pool: PgPool,
}

impl FiscalNoteSupplies {
    /// Over connections of its own: weighing asks inside the transaction that writes the ticket.
    pub fn new(pool: &PgPool) -> Self {
        Self {
            pool: connections_apart(pool),
        }
    }
}

#[async_trait]
impl weighing::NoteSupplies for FiscalNoteSupplies {
    fn lock_key(&self, ticket_id: Uuid) -> String {
        fiscal::invoice_ticket_key(ticket_id)
    }

    async fn note_of(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
    ) -> Result<Option<weighing::TicketNote>, RepositoryError> {
        let Some(note) = fiscal::find_note_of_ticket(&self.pool, company_id, ticket_id).await?
        else {
            return Ok(None);
        };
        let purchase = finance::find_input_purchase_of_note(
            &self.pool,
            company_id,
            note.id,
            note.input_purchase_id,
        )
        .await?;
        Ok(purchase
            .map(purchase_ref)
            .filter(fiscal::PurchaseRef::puts_supplies_in_stock)
            .map(|_| weighing::TicketNote {
                id: note.id,
                number: note.number,
            }))
    }
}
