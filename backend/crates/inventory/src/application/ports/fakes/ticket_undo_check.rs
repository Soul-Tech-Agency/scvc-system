use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::ticket_undo_check::TicketUndoCheck;

#[derive(Default)]
pub struct FakeTicketUndoCheck {
    refused: Option<(Uuid, String)>,
}

impl FakeTicketUndoCheck {
    pub fn refusing(ticket_id: Uuid, message: &str) -> Self {
        Self {
            refused: Some((ticket_id, message.to_string())),
        }
    }
}

#[async_trait]
impl TicketUndoCheck for FakeTicketUndoCheck {
    async fn check(&self, _actor: &Actor, ticket_id: Uuid) -> Result<(), UseCaseError> {
        match &self.refused {
            Some((id, message)) if *id == ticket_id => Err(UseCaseError::ForbiddenBecause {
                permission: "linked_ticket:manage",
                message: message.clone(),
            }),
            _ => Ok(()),
        }
    }
}
