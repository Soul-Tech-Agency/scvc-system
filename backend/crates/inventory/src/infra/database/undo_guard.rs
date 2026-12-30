use async_trait::async_trait;
use shared_kernel::RepositoryError;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::application::ports::undo_check::{UndoAccounts, UndoCheck};

/// The check again, inside the reversal's transaction and on its connection, so a payment made at
/// the same instant never goes through with it.
#[async_trait]
pub trait UndoGuard: UndoCheck {
    /// `Conflict` when an account changed since the check or is being changed now, without waiting.
    async fn hold(
        &self,
        conn: &mut PgConnection,
        company_id: Uuid,
        accounts: &UndoAccounts,
    ) -> Result<(), RepositoryError>;
}

#[cfg(test)]
pub mod fakes {
    use super::*;
    use crate::application::ports::fakes::undo_check::FakeUndoCheck;

    /// Holds nothing but what the check of the same fake answers.
    #[async_trait]
    impl UndoGuard for FakeUndoCheck {
        async fn hold(
            &self,
            _: &mut PgConnection,
            _: Uuid,
            accounts: &UndoAccounts,
        ) -> Result<(), RepositoryError> {
            match accounts == self.accounts() {
                true => Ok(()),
                false => Err(RepositoryError::Conflict("finance.titles".to_string())),
            }
        }
    }
}
