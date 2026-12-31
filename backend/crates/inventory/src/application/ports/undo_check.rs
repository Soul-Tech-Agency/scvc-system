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
}
