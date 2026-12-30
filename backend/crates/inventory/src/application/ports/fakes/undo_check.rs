use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{Actor, Detailed, DetailedStatus, PathMessage, UseCaseError};
use uuid::Uuid;

use crate::application::ports::undo_check::{UndoAccounts, UndoCheck, UndoneOperations};

#[derive(Default)]
pub struct FakeUndoCheck {
    accounts: UndoAccounts,
    paid: Option<Uuid>,
    asked: Mutex<Vec<UndoneOperations>>,
}

impl FakeUndoCheck {
    /// The account isn't paid, and this is its version.
    pub fn with_account(mut self, id: Uuid, version: i64) -> Self {
        self.accounts.insert(id, version);
        self
    }

    pub fn paid(id: Uuid) -> Self {
        Self {
            paid: Some(id),
            ..Self::default()
        }
    }

    pub fn accounts(&self) -> &UndoAccounts {
        &self.accounts
    }

    pub fn asked(&self) -> Vec<UndoneOperations> {
        self.asked.lock().unwrap().clone()
    }
}

#[async_trait]
impl UndoCheck for FakeUndoCheck {
    async fn check(
        &self,
        _: &Actor,
        operations: &UndoneOperations,
    ) -> Result<UndoAccounts, UseCaseError> {
        self.asked.lock().unwrap().push(operations.clone());
        match self.paid {
            Some(id) => Err(Detailed::new(
                DetailedStatus::UnprocessableEntity,
                "title_has_settlements",
                "A conta já tem baixas. Estorne as baixas antes.",
            )
            .with_details(vec![PathMessage::new("title_id", id.to_string())])
            .into()),
            None => Ok(self.accounts.clone()),
        }
    }
}
