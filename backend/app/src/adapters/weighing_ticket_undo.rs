use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

/// #173: the acceptance of an entry already used is refused as the ticket's undo would be.
pub struct WeighingTicketUndo(pub weighing::LinkedUndo);

#[async_trait]
impl inventory::TicketUndoCheck for WeighingTicketUndo {
    async fn check(&self, actor: &Actor, ticket_id: Uuid) -> Result<(), UseCaseError> {
        self.0.check(actor, ticket_id).await.map(drop)
    }
}
