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
}
