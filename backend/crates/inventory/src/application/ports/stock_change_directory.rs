use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{CallerKind, Page, UseCaseError};
use uuid::Uuid;

/// The audit actions of a movement a person registers.
pub const STOCK_CHANGE_ACTIONS: &[&str] = &[
    "inventory.movement.register",
    "inventory.movement.register_batch",
];

/// A loss, adjustment or correction registered by hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockChange {
    pub movement_id: Uuid,
    pub kind: MovementKind,
    pub without_charge: bool,
    pub product_id: Uuid,
    pub reason: Option<String>,
    pub registered_by: CallerKind,
    pub registered_at: DateTime<Utc>,
}

#[async_trait]
pub trait StockChangeDirectory: Send + Sync {
    /// The company's newest `limit` changes since `since`, newest first, without the ones
    /// `except_user_id` registered, and how many there are in all.
    async fn registered_since(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
        except_user_id: Uuid,
        limit: i64,
    ) -> Result<Page<StockChange>, UseCaseError>;
}
