use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

/// What `weighing` knows of the ticket behind an exit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitTicket {
    pub code: String,
    /// The ticket has a harvest of its own, which wins over the rule.
    pub harvest_chosen: bool,
    /// Its posting or its undoing hasn't been answered yet.
    pub stock_working: bool,
}

#[async_trait]
pub trait ExitTicketDirectory: Send + Sync {
    /// By ticket; one removed, or of another company, is absent.
    async fn exit_tickets(
        &self,
        company_id: Uuid,
        ticket_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, ExitTicket>, UseCaseError>;
}
