use std::collections::BTreeMap;

use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

/// What a reversal is about to undo in the finance: the purchases by their own ids, the sales and
/// the withdrawals by the movements that created them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UndoneOperations {
    pub purchase_ids: Vec<Uuid>,
    pub input_purchase: Option<UndoneInputPurchase>,
    pub movement_ids: Vec<Uuid>,
}

/// An input purchase undone whole, or one receipt of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoneInputPurchase {
    pub id: Uuid,
    /// The receipts whose entries leave the stock; none of a purchase that entered at its register.
    pub receipt_ids: Vec<Uuid>,
    pub whole: bool,
    /// As typed: the finance judges it when it keeps it.
    pub reason: Option<String>,
}

/// What the check read, to be held in the reversal's transaction.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UndoAccounts {
    /// The accounts of the operations by id, each with its version.
    pub titles: BTreeMap<Uuid, i64>,
    /// `None` while the finance keeps nothing of the undo; the reversals then keep the reason, and
    /// one receipt isn't undone.
    pub input_purchase: Option<InputPurchaseHold>,
}

/// The input purchase at the version the check read, with what its undo records there.
#[derive(Debug, Clone, PartialEq)]
pub struct InputPurchaseHold {
    pub id: Uuid,
    pub version: i64,
    pub receipt_ids: Vec<Uuid>,
    pub whole: bool,
    pub reason: Option<String>,
    pub action: ActionPerformed,
}

impl UndoAccounts {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.titles.is_empty() && self.input_purchase.is_none()
    }
}

impl<const N: usize> From<[(Uuid, i64); N]> for UndoAccounts {
    fn from(titles: [(Uuid, i64); N]) -> Self {
        Self {
            titles: BTreeMap::from(titles),
            input_purchase: None,
        }
    }
}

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
    /// the sale, or with no such message left.
    async fn unapplied_charge(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<UnappliedCharge>, UseCaseError>;
}
