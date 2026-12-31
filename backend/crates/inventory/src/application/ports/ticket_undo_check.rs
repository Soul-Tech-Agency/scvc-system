use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

/// Who may undo a ticket linked to a nota, a contract or a bill (#173): refuses with the words the
/// ticket's own undo would use, so nothing is accepted that would then be refused there.
#[async_trait]
pub trait TicketUndoCheck: Send + Sync {
    async fn check(&self, actor: &Actor, ticket_id: Uuid) -> Result<(), UseCaseError>;
}
