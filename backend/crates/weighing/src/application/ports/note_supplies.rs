use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

/// The received note tied to a ticket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketNote {
    pub id: Uuid,
    pub number: String,
}

#[async_trait]
pub trait NoteSupplies: Send + Sync {
    /// The note of the ticket whose purchase of supplies puts the goods in the stock. Asked inside
    /// the transaction that sends the ticket there.
    async fn note_of(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
    ) -> Result<Option<TicketNote>, RepositoryError>;
}
