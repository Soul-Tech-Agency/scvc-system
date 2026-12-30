use std::collections::BTreeMap;

use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

/// What a reversal is about to undo in the finance: the purchases by their own ids, the sales and
/// the withdrawals by the movements that created them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UndoneOperations {
    pub purchase_ids: Vec<Uuid>,
    pub input_purchase_ids: Vec<Uuid>,
    pub movement_ids: Vec<Uuid>,
}

/// The accounts of the operations by id, each with the version the check read.
pub type UndoAccounts = BTreeMap<Uuid, i64>;

/// Where the message of a grain-debt charge that finance hasn't applied is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnappliedCharge {
    /// In the queue, to be delivered or tried again.
    Waiting,
    /// Failed for good: only an operator puts it back in the queue.
    GaveUp,
}

/// User, 2026-12-29: an operation that still has money isn't undone. Finance's answer, read by
/// inventory through the composition root.
#[async_trait]
pub trait UndoCheck: Send + Sync {
    /// 422 `title_has_settlements` while one of the operations still has money.
    async fn check(
        &self,
        actor: &Actor,
        operations: &UndoneOperations,
    ) -> Result<UndoAccounts, UseCaseError>;

    /// The message that can still open the bill of the charge of this movement: undone before it is
    /// applied, the charge would get a bill with the grain already back. `None` once finance has
    /// the sale, with no such message left, and while finance doesn't say.
    async fn unapplied_charge(
        &self,
        _company_id: Uuid,
        _movement_id: Uuid,
    ) -> Result<Option<UnappliedCharge>, UseCaseError> {
        Ok(None)
    }
}
