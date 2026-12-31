use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::value_objects::ticket_link::TicketLink;

#[async_trait]
pub trait TicketLinkDirectory: Send + Sync {
    async fn links(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
    ) -> Result<Vec<TicketLink>, UseCaseError>;

    /// The received note tied to the ticket, apart from `links`: the reviews of what the scale
    /// changed or removed keep those, and say that a note linked there was sent to SEFAZ.
    async fn received_note(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
    ) -> Result<Option<TicketLink>, UseCaseError>;
}
