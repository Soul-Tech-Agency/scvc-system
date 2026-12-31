use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[async_trait]
pub trait TicketCodes: Send + Sync {
    /// The code of each of these tickets of the company; a removed one is absent.
    async fn codes(
        &self,
        company_id: Uuid,
        ticket_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError>;
}
